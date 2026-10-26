<script>
	/**
	 * **The drawer** — one list, whichever of the household / the box's own
	 * threads is standing in it.
	 *
	 * The owner's ruling (2026-09-27): the drawer is **one switcher over two
	 * partitions by who you are talking to** (`lib/rooms.js`: `people_rows` /
	 * `lyra_rows`). *People* is the household's roster — one row per person,
	 * always standing, the channel you have with them where there is one and a
	 * fresh draft where there is not, the group chats among them, **every chat by
	 * its newest message** (the owner's ask, 2026-09-28 — **on a phone the same
	 * list is drawn the other way up**, `lib/rooms.js::thumb_rows`: oldest first,
	 * so the newest chat stands nearest the thumb, and the list opens at that
	 * floor, `lib/pin.js`; a desk keeps the order it was given) and
	 * **`New group chat` at the floor** — and *Lyra* is the box's own threads,
	 * each reading its own name, with her fresh-thread row at that tab's floor.
	 * A person's row opens or starts their chat; the two floor rows are the
	 * doors that *begin* something (a thread of the box's, a group). A room you
	 * are already in is edited on its own settings screen (the chat header's
	 * `Settings`), never from a row here: no pencil, no bin, no `+ New group`
	 * from the old drawer's days. The switcher that moves the list is
	 * `Switcher.svelte`, placed by **touch**; the list below is the same
	 * `{#each}` whichever tab stands.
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
	 * **The floor rows are the drawer's own small flows**: `New group chat`
	 * (`people_rows`, the People tab) opens the picker that *starts* a group
	 * (`NewGroup.svelte` → `start_group` → `store/room.js::start_room`), and her
	 * new-thread row opens an empty thread of hers. Nothing is saved before the
	 * first send. Escape's ladder is the App's: this answers `escape()` for the
	 * one transient it owns — the group picker.
	 */
	import { onDestroy } from "svelte"
	import {
		assistant_name, conversations, conversations_arrived, current_id,
		drawer_tab, enter_chat, load_people, me$, new_chat, people$,
		room, row_view, search_chats, shown_room, sidebar_open, start_room, switch_chat,
	} from "./store.js"
	import { phone } from "./lib/env.js"
	import {
		EXIT_GROUP, door_lit, face_of, faces_of, LYRA, lyra_hits, lyra_rows, one_to_one_with, others, PEOPLE,
		people_matching, people_rows, thumb_rows,
	} from "./lib/rooms.js"
	import { pin } from "./lib/pin.js"
	import {
		clean, has_query, is_answered, latest, search_key, split, step,
	} from "./lib/search.js"
	import { when } from "./lib/time.js"
	import NewGroup from "./NewGroup.svelte"
	import ConvRow from "./ConvRow.svelte"
	import Switcher from "./Switcher.svelte"
	import LyraMark from "./LyraMark.svelte"
	import PeopleMark from "./PeopleMark.svelte"
	import UserImg from "@comps/UserImg.svelte"
	import Wait from "./Wait.svelte"

	/** In front is "the window is visible and focused" (`lib/read.js`): a row's
	 *  dot is only the box's unread where the app stands in front. */
	export let front = false
	/** Leaving a chat for another: the App's fan-out for everything that
	 *  belonged to the old one — the menus, the rows' controls, the selection —
	 *  and the composer's own blank. */
	export let on_leave = () => {}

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
	/** **The list the drawer draws on a phone** (the owner's ask, 2026-10-05): the
	 *  standing rows the other way up — oldest first, so the newest chat stands
	 *  nearest the thumb (`lib/rooms.js::thumb_rows`; her fresh-thread row keeps
	 *  the floor, and `New group chat` leaves it for the head — the sheet's own
	 *  `.pinned` rules below) — and it opens at that floor (`lib/pin.js`). A desk
	 *  keeps `rows` as they are; the search's answers and the group picker do not
	 *  come through here at all (`listed` below), because a finding is not a
	 *  place. */
	$: standing = $phone ? thumb_rows(rows) : rows

	// ── Leaving the chat you are in ─────────────────────────────────────
	/** **A draft belongs to the chat it was typed in** (`lib/attach.js`'s tray
	 *  holds the chips, `lib/draft.js` keeps them): the App's `on_leave` fans
	 *  the wipe out — the transients of every surface, then `Composer.svelte`'s
	 *  `drop()`, which files the draft under the old chat's id and blanks the
	 *  box. It runs *before* `switch_chat`/`new_chat`, while the tray is still
	 *  the old chat's, which is what lets the chips be saved. */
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
	$: listed = tab === PEOPLE && searching ? people_found : standing

	function on_search_input() {
		// Typing takes the list back from the group picker: one place, one
		// answer, and the last thing your hand touched is the one in front.
		if (group_picking) close_group()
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
		if (next === tab && !group_picking) return
		if (group_picking) close_group()
		drawer_tab.set(next)
		if (next === LYRA && has_query(query)) on_search_input()
	}

	// ── The People tab's floor: a group, started by picking people ─────
	/** The list is the picker's now (`NewGroup.svelte`): the drawer's own small
	 *  door, at the same floor as her new-thread row in the other tab. It is a
	 *  *start*, not an edit — the room you are in has its own settings screen
	 *  (`Settings` in the chat header's `⋯` menu), and this one is where a new
	 *  room begins. */
	let group_picking = false

	/** The door opens: the roster is the list, one request a session. */
	function open_group() {
		clear_search()
		group_picking = true
		load_people()
	}

	/** The picker is done without starting anything (its own row at the floor,
	 *  `lib/rooms.js::EXIT_GROUP`, a tab tap, a query typed over it): the drawer
	 *  stays where it is, and nothing was saved. */
	function close_group() {
		group_picking = false
	}

	/** **The confirm starts the group** (`store/room.js::start_room`): the people
	 *  picked, whether the box is one of them, and the room's own name when the
	 *  picker's field carried one. A group is a conversation of its own, so this
	 *  leaves the chat you were in for a fresh draft — the way a person's fresh
	 *  row does (`pick_person`) — and the first send carries the room
	 *  (`hold_room`): nothing is saved before you say something, and no empty
	 *  room appears on anybody else's screen. The name is set at that birth, by
	 *  the box itself (`ends.rs::born_title`), so nothing here renames anything
	 *  afterwards. */
	function start_group(names, assistant, title) {
		clear_search()
		on_leave()
		new_chat()
		if ($phone) enter_chat()
		group_picking = false
		start_room(names, assistant, title)
	}

	/** Escape, wherever the focus is: the group picker comes first in the App's
	 *  ladder, and this answers whether it was standing. */
	export function escape() {
		if (!group_picking) return false
		close_group()
		return true
	}

	/** **A person's row is the door to their chat**: the channel you have with
	 *  them if one appeared while the drawer stood (`lib/rooms.js`,
	 *  `one_to_one_with`), else a fresh draft with them. **The draft is the safe
	 *  half** — `store.js`'s `start_room` holds the room on this device and the
	 *  first send carries it, so nothing is saved until you say something and no
	 *  empty room appears on anybody else's screen. **A person's own chat begins
	 *  with the two of you**: her place is an argument and never a default (the
	 *  owner's report — a tap on a name used to start the chat with the box
	 *  already in it), and the room's own settings screen is where she is asked
	 *  for later (`ChatSettings.svelte`). */
	function pick_person(person) {
		const one = one_to_one_with($conversations, $me$, person)
		if (one) return open(one.id)
		clear_search()
		on_leave()
		new_chat()
		if ($phone) enter_chat()
		start_room([person], false)
	}

	/** **A fresh row's tap, whichever door it is** (`Sidebar.svelte`'s one
	 *  `{#each}` draws all three): the box's own new thread, a person with no
	 *  channel yet, or the People tab's floor — the group door. Each begins
	 *  something of its own; a chat that exists is a `ConvRow`, above. */
	function fresh_tap(r) {
		if (r.draft) start_new()
		else if (r.group) open_group()
		else pick_person(r.user)
	}

	onDestroy(() => {
		clearTimeout(search_timer)
	})

	/** **The list is pinned to its floor on a phone** (`lib/pin.js`): a standing
	 *  list is the only thing that opens at its floor — the search's answers and
	 *  the group picker are not lists of chats, and read from their top — and a
	 *  desk is not pinned at all. `tab` names the standing list, so the other tab
	 *  opens at its own floor. */
	$: pinned = $phone && !searching && !group_picking

	/** **The list's head row wears the corner's dodge with the search** (the owner's
	 *  ask, 2026-10-04: *the first conversation should also shift along with the
	 *  search*). On a phone the drawer is the whole screen, so the parked gear's
	 *  corner sits over the list's top: the search row pays it sideways
	 *  (`.notch-clear`, `.sidebar-top`) and the row right under it is the one the
	 *  crescent reaches — so it takes the same class, and the two read as one edge.
	 *
	 *  **It is the row that stands first on the screen, never the first the array
	 *  holds.** On a phone the list is turned over and People's group door is
	 *  lifted to the head (`class:pinned`), so the row under the crescent is the
	 *  door — and the first chat, now a row lower, pays nothing (owner,
	 *  2026-10-05: *the new group chat button, when placed at the top, needs the
	 *  gear control instead of the first element in the chat*). Her tab, the
	 *  search's answers and every desk dodge at `i === 0`, where the first drawn
	 *  row really is the first on screen. Which is why this is asked here and
	 *  worn by both writers of a row (`ConvRow` and the fresh rows). On a desk
	 *  nothing dodges: the drawer is the screen's left edge and the gear's corner
	 *  is tavla's right one (`corner`, `@stores/registry`). */
	const notch_head = (row, i) => $phone && (door_lifted ? !!row?.group : i === 0)
	/** Is People's group door standing at the head of the list? (`pinned`, below) */
	$: door_lifted = pinned && listed.some((row) => row?.group)
</script>

<!-- **The machine stays parked** — and that is the test the doctrine asks
     (`docs/ui/chrome.md`): *would you expect the corner gear to be tappable
     right now?* On a phone the list **is** the main screen (the chat stands down
     behind it, `App.svelte`'s `list-front`), so the gear is the way out of it
     and keeps the corner it parks in — a `Takeover` would roll it out to a
     berth, where it takes no taps (`Machine.svelte`) and the ask is the wrong
     one. So the list is **furniture** and pays the notch: on a phone the head
     row and the row right under it, sideways (`.sidebar-top` and the list's
     head row, `notch_head`). On a desk the drawer is the screen's left
     edge and the gear's corner is tavla's right one (`corner`,
     `@stores/registry`), so nothing here pays anything. -->
<aside class="sidebar" class:serration-pad={!$phone}>
	<!-- **The drawer's head** (`Switcher.svelte`): the two destinations,
	     `People | Lyra` — the list column's own switch at its top, and the
	     thumb line under the list on a touch screen (`index.scss` places it by
	     the pointer; the words are a destination switcher — the drawer's own
	     head, not the chat's). One component, and one list below it. -->
	<Switcher {tab} assistant={$assistant_name} on_pick={pick_tab} />
	<div class="sidebar-top" class:notch-clear={$phone}>
		<!-- **The head row pays the corner on a phone** (the notch discipline,
		     `docs/ui/chrome.md`): the list is the whole screen there, so the
		     search field's right end is where the parked gear stands — one line,
		     so it starts past it (`.notch-clear`). On a desk the drawer's own
		     edge is the screen's left one and the gear's is the right: the same
		     class would indent a column that collides with nothing. -->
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
	<nav class="conv-list" class:pinned={pinned} use:pin={{ on: pinned, key: tab }}>
		{#if group_picking}
			<!-- **The group door's picker** takes the list's place, the way the
			     search's answers do: one list, one answer. It picks people, and its
			     confirm — wearing the door's own name, `New group chat` — begins a room
			     of its own (`NewGroup.svelte`, `start_group`), named at the birth when
			     the field above it carried one.
			     **The way out is the door's own row**, standing where the door stands
			     (the owner's ruling, 2026-09-28; and 2026-10-06: *exit button should
			     always be where the new group chat button is*): the ✕ at the picker's
			     top was a reach up the screen, and this row is where the thumb
			     already is — the floor on a desk, the head on a phone, since that is
			     where a phone lifted the door (`.lifted`, the rules below). -->
			<NewGroup
				people={$people$}
				me={$me$}
				assistant={$assistant_name}
				on_start={start_group}
			/>
			<!-- The same row, saying how to leave (`lib/rooms.js::EXIT_GROUP`): in the
			     door's own place, in the shape the door wore — the group's mark, the
			     words in its place. A tap closes the picker, and nothing was saved.
			     On a phone the door stands at the head (the `.pinned` rules), and
			     this row takes that lift itself, because the picker opens `pinned`
			     off — a list of people is read from its top.
			     **It dodges the corner with the door it stands in for**: at the head
			     the parked gear's crescent reaches it, exactly as it reached the
			     lifted door (`notch_head`), so it wears the same class.
			     **It is lit while it stands**: the picker is the state on screen, and
			     this is the door that mode is entered and left by — the same edge a
			     conversation's row wears while it is the chat (`conv-item.active`),
			     so a mode reads like a room. It is only ever drawn while the picker
			     is on, which is why the class is not a condition. -->
			<div
				class="conv-item fresh new-group active"
				class:lifted={$phone}
				class:notch-clear={$phone}
				role="button"
				tabindex="0"
				title={EXIT_GROUP}
				on:click={close_group}
				on:keydown={(e) => e.key === "Enter" && close_group()}
			>
				<PeopleMark size={22} plus />
				<span class="conv-text"><span class="conv-title">{EXIT_GROUP}</span></span>
			</div>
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
					class:active={hit.id === $shown_room}
					class:cursor={i === cursor}
					class:notch-clear={notch_head(hit, i)}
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
			{#each listed as r, i (r.key)}
				{#if r.conv}
					{@const row = row_view(r.conv, $me$, $shown_room, front, r.title)}
					<ConvRow
						conv={r.conv}
						{row}
						faces={faces_of(others(r.conv.members, $me$), $people$.list)}
						assistant={$assistant_name}
						active={r.conv.id === $shown_room}
						notch_clear={notch_head(r, i)}
						on_open={() => open(r.conv.id)}
					/>
				{:else}
					<!-- A **fresh row**, and there is no chat on it: a person you
					     have **no channel with yet** — a tap starts the draft
					     `store.js` holds until the first send carries it, nothing
					     saved before then — the box's own new-thread row at her
					     tab's foot (a tap opens an empty thread of hers,
					     `lib/rooms.js::lyra_rows`), or the People tab's own
					     floor, `New group chat` (a tap opens the small picker that
					     starts a group, `start_group`). Face and name only: no
					     second line, no time, no dot, no acts, because there is no
					     conversation to say them about. -->
					<!-- **A door alight when it is the chat on screen**
					     (`lib/rooms.js::door_lit`): a tap on this row put a draft in the
					     pane — the box's new chat, or a person you have no channel with —
					     and there is no conversation row to wear the lit class for it, so
					     the door does. It is also dashed (`new-thread`/`new-group`, the
					     sheet's own rule): the one thing a row shaped like a chat must
					     still say is that it is not one. -->
					<div
						class="conv-item fresh"
						class:notch-clear={notch_head(r, i)}
						class:new-thread={r.draft}
						class:new-group={r.group}
						class:active={door_lit(r, $room, $current_id, $me$)}
						role="button"
						tabindex="0"
						title={r.title}
						on:click={() => fresh_tap(r)}
						on:keydown={(e) => e.key === "Enter" && fresh_tap(r)}
					>
						{#if r.draft}
							<LyraMark size={22} />
						{:else if r.group}
							<PeopleMark size={22} plus />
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

	/* The two tabs' doors stand at their lists' feet, in the same slot: the box's
	   own new-thread row at the Lyra tab's (`lib/rooms.js::lyra_rows` — the box
	   is a place to work, many threads, and this row is where another begins) and
	   `New group chat` at People's (`people_rows`). One rule, both floors, so
	   the two tabs read alike — **on a desk, and on a phone for her row alone**:
	   a phone lifts `New group chat` to the head under the search (`.pinned`,
	   below), because it begins a picker and the foot belongs to the chats —
	   and the picker's own way out follows it there (`.lifted`, below), so the
	   row you entered by is the row you leave by, in the one place.

	   **A door, not a thread** (the owner's ask, 2026-10-02): both wear a mark
	   and a name in the shape of a row that is a chat, and neither is one — there
	   is no conversation behind either until the tap. A **dashed** edge is how
	   this sheet already says *this is not what it is shaped like*
	   (`.message.failed`, `index.scss`), and it is the one mark that survives
	   being dimmed, hovered and lit like the rows above it. The person's own
	   fresh row is not one of these: there is a chat to be had with them, and
	   its row reads as that chat. */
	:global(main.tavla) .sidebar .conv-item.new-thread,
	:global(main.tavla) .sidebar .conv-item.new-group {
		margin-top: auto;
		outline: 1px dashed var(--border, #526980);
		outline-offset: -1px;
		/* **A door is not a chat, so it does not scroll with them** (owner,
		   2026-10-05: *the new chat with Lyra shouldn't scroll with everything
		   else*). The list is the scroller (`index.scss`, `.conv-list`) and a
		   door is the drawer's own furniture standing at its foot — pinned to
		   the scrollport's own edge, it stays where the hand left it while the
		   chats run past it, and its static position is still the foot the auto
		   margin puts it at, so a list shorter than the column looks untouched.
		   The ground is the drawer's own (`--background-alt`, `.sidebar`'s): a
		   row that stays put while rows move under it must not let them read
		   through it. A phone lifts the group door to the head and pins it to
		   that edge instead (the `.pinned` rules below). */
		position: sticky;
		bottom: 0;
		background: var(--background-alt, #1a242f);
	}

	/* **The chats stack up from the floor on a touch device** (`.pinned`, the
	   same flag `lib/pin.js` opens the list with). The list is turned over
	   (`lib/rooms.js::thumb_rows`) so the newest chat is the last row — but the
	   doors below carry their own `margin-top: auto`, which puts the free space
	   *between* the chats and them: a household of three drew its three rows at
	   the top of a tall empty list, with `New group chat` alone at the foot, and
	   the chat the thumb reached for as far from it as it was before the turn
	   (owner, 2026-10-05, looking at exactly that screen). So the auto margin
	   moves to the row that is drawn first and the doors give theirs up: the
	   whole block — chats, then the doors at their own floor — sits at the foot,
	   and the space that is left is above it, where the older chats are.

	   The first-drawn row is where an auto margin is *safe* to put it: with no
	   free space it resolves to zero and the list scrolls like any other, which
	   is the one thing `justify-content: flex-end` gets wrong (it leaves the
	   overflowing rows above the top edge, unreachable).

	   **And the group door itself goes up under the search** (the owner's next
	   look at the same screen, 2026-10-05: *new group chat needs to move to the
	   top now, on touchscreens only, under search* — and only that one: *I said
	   the new group chat button NOT the new chat with Lyra button*). On a phone
	   the foot is the one place a finger is, and it belongs to the chats — and
	   `New group chat` begins a *picker*, which is a heavier thing to hit while
	   reaching for a row. Her fresh-thread row is the opposite case: on her tab
	   it is the begin a hand actually reaches for, so it keeps the foot it has
	   always had, as the last row the chats run into. Only the group door gets
	   `order: -1`; both keep `margin-top: 0` so the free space stays the one
	   above the chats (`justify-content` is never asked, for the reason above). */
	:global(main.tavla) .sidebar .conv-list.pinned > :global(:first-child) {
		margin-top: auto;
	}

	:global(main.tavla) .sidebar .conv-list.pinned .conv-item.new-thread,
	:global(main.tavla) .sidebar .conv-list.pinned .conv-item.new-group {
		margin-top: 0;
	}

	:global(main.tavla) .sidebar .conv-list.pinned .conv-item.new-group {
		order: -1;
		/* …and it pins to the head it was lifted to, not to the foot it left. */
		top: 0;
		bottom: auto;
	}

	/* **The way out stands where the way in stood** (owner, 2026-10-06: *exit
	   button should always be where the new group chat button is*). A phone lifts
	   `New group chat` to the head under the search (above) — and the picker takes
	   the list's place with `pinned` **off**, because a list of people is read
	   from its top, so the exit row cannot inherit the lift from the nav: it
	   carries it itself, and lands in the door's own slot. One rule, both
	   readings of the row. On a desk neither moves: the door and its exit both
	   stand at the floor, where the desk's door has always been. */
	:global(main.tavla) .sidebar .conv-list .conv-item.new-group.lifted {
		order: -1;
		margin-top: 0;
		top: 0;
		bottom: auto;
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
		padding: 0.45rem 0.65rem;
		font: inherit;
		font-size: 0.85rem;
		color: inherit;
		background: var(--background-body, #202b38);
		border: 1px solid var(--border, #526980);
		border-radius: 0.4rem;
		outline: none;
	}

	/* **In the island's own hue** (the owner's word, 2026-09-28): the field's edge
	   turns the shell's focus colour — `--focus`, the accent chroma at the hue
	   this island was tilted to — never a fixed amber, and never a ring (taken
	   back in `index.scss`). The token is the island's (`--focus-edge`), so this
	   file names no colour of its own. */
	:global(main.tavla) .sidebar .conv-search:focus {
		border-color: var(--focus-edge);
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