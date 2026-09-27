<script>
	import { onDestroy, onMount } from "svelte"
	import Takeover from "@comps/Takeover.svelte"
	import PassedSince from "@comps/PassedSince.svelte"
	import {
		messages, busy, error, send, stop, new_chat, switch_chat, delete_chat, rename_chat,
		conversations, conversations_arrived, current_id, sidebar_open, transcript, user_settings,
		thinking, thinking_changed, set_thinking,
		attachments, uploading, attach, unattach, clear_attachments,
		search_chats, copy_export,
		room, in_room, me$, people$, load_people, start_room, current_title,
		assistant_name, composer_wait, answering, row_view, marks,
	} from "./store.js"
	import { autoscroll } from "./lib/autoscroll.js"
	import { autogrow } from "./lib/autogrow.js"
	import { left_behind } from "./lib/attach.js"
	import { touch } from "./lib/env.js"
	import { EFFORT_LEVELS, EFFORT_WORD, effort_bars, effort_said } from "./lib/effort.js"
	import { clean, latest, step, split } from "./lib/search.js"
	import { and_names, faces_of, mention_hint, named_room, one_to_one_with, NEW_CHAT } from "./lib/rooms.js"
	import { in_front } from "./lib/read.js"
	import { href as export_href, file_name } from "./lib/export_md.js"
	import { absolute, iso } from "./lib/time.js"
	import { socket_status$ } from "@stores/socket"
	import UserMessage from "./UserMessage.svelte"
	import AssistantMessage from "./AssistantMessage.svelte"
	import FileChips from "./FileChips.svelte"
	import RoomChips from "./RoomChips.svelte"
	import Picker from "./Picker.svelte"
	import UserImg from "@comps/UserImg.svelte"

	let input = ""
	let input_el
	let file_el

	/** The files a send left behind — chips that never landed, said under the
	 *  tray for a while after the send went without them. Silence about that
	 *  would be a lie: the message is missing something the person asked for. */
	let tray_note = []
	let tray_timer = null

	// ── Files (lib/attach.js holds them; these are the two ways in) ────
	/** A drag is over the chat — the veil says "let go", and a drag ends with
	 *  a drop, a leave *or* Escape, so it is counted, not a bool. */
	let dragging = 0

	const holds_files = (dt) => [...(dt?.types || [])].includes("Files")

	function on_files(list) {
		if (list?.length) attach(list)
	}

	function pick_files(e) {
		on_files(e.target.files)
		// Clearing it lets the same file be picked twice in a row.
		e.target.value = ""
	}

	function on_paste(e) {
		const files = [...(e.clipboardData?.files || [])]
		if (!files.length) return
		// A pasted picture is the message; the text it came with is not.
		e.preventDefault()
		on_files(files)
	}

	function on_dragenter(e) {
		if (holds_files(e.dataTransfer)) {
			e.preventDefault()
			dragging++
		}
	}

	function on_dragover(e) {
		if (!holds_files(e.dataTransfer)) return
		e.preventDefault()
		e.dataTransfer.dropEffect = "copy"
	}

	function on_dragleave(e) {
		// Out of the window with no element taking the drag: the counter can't
		// be trusted any more, so the veil goes rather than sticking.
		if (!e.relatedTarget) dragging = 0
		else if (dragging > 0) dragging--
	}

	function on_drop(e) {
		if (!holds_files(e.dataTransfer)) return
		e.preventDefault()
		dragging = 0
		on_files(e.dataTransfer.files)
	}

	// Narrow, the sidebar is a drawer over the chat — a takeover, so the
	// corner gear steps aside (docs/ui/chrome.md). Wide, it is a column
	// beside it: furniture, which pays the notch like everything else.
	const mq = typeof window !== "undefined" ? window.matchMedia("(max-width: 40rem)") : null
	let narrow = mq?.matches ?? false
	onMount(() => {
		const on = (e) => (narrow = e.matches)
		mq?.addEventListener("change", on)
		return () => mq?.removeEventListener("change", on)
	})

	async function submit() {
		// Trimmed: the box stores it that way (a markdown line). A message may
		// be files and no words — then the files are the message.
		const text = input.trim()
		if ((!text && !$attachments.length) || $uploading || $composer_wait) return
		input = ""
		if (input_el) input_el.style.height = ""
		const sent = await send(text)
		// A failed POST returns the text to the input box (rule 4) — unless
		// something new is already being typed there. The files come back on
		// their own (store.js). A send the transport never answered is **not** a
		// failure: it is queued in the log, and the words are already there.
		if (sent && !sent.ok && !sent.queued && !input) input = text
		// A file that never landed is not sent (`attach.js`'s `take` takes only
		// what did), and it is not silently left behind either: the words are the
		// person's and are not held hostage to a file, so the send goes — and the
		// tray says what went without it.
		if (sent?.ok || sent?.queued) {
			const left = left_behind($attachments)
			if (left.length) {
				tray_note = left
				clearTimeout(tray_timer)
				tray_timer = setTimeout(() => (tray_note = []), 8000)
			}
		}
	}

	function on_keydown(e) {
		if (e.key === "Enter" && !e.shiftKey && !touch) {
			e.preventDefault()
			submit()
		}
	}

	// ── The drawer ────────────────────────────────────────────────────
	function conv_title(c) {
		return c.title || NEW_CHAT
	}

	/** What the box answers as. **One box, one name on a screen**: the name the
	 *  household gave it (`assistant.name`) is what the header's chips, the
	 *  picker and the mention hint all say, so the empty state says that one —
	 *  the model's own name (`models.big_name`) stands in only while the view
	 *  has not landed, or for a box nobody has named. */
	$: called = $assistant_name || $user_settings?.model || "the model"

	/** What an empty-looking view says while the box has not answered: the ask
	 *  is out, or it cannot be made. Neither is "nothing here" — that is an
	 *  answer's word, and saying it before the box spoke is how a quiet moment
	 *  read as an empty room (docs/ui/plan.md §Owed, T2). */
	$: unanswered = $socket_status$ ? "Can't reach the box just now." : "Looking…"

	// ── Search (docs/tavla.md §3) ───────────────────────────────────────
	// The input sits at the top of the drawer and its answers *replace* the
	// list while there is a query in it: one list, one place to look, nothing
	// to close afterwards. The finding is the box's (`search` on the socket);
	// this side owns the query, the ticket, and where the cursor stands
	// (lib/search.js, tested bare).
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

	/** A query in the box means results: the list is the answers now. */
	$: searching = clean(query) !== ""
	/** The answer on screen is the answer to *this* query — so an empty list
	 *  is "nothing matches" and not "not back yet". */
	$: answered = searching && asked === clean(query)

	function on_search_input(e) {
		// The box's own text, whatever order Svelte runs the binding and this
		// handler in; assigning it here keeps both halves honest.
		query = e?.currentTarget?.value ?? query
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

	function search_key(e) {
		if (e.key === "Escape") {
			e.preventDefault()
			clear_search()
			return
		}
		if (!searching || !hits.length) return
		if (e.key === "ArrowDown" || e.key === "ArrowUp") {
			e.preventDefault()
			cursor = step(cursor, hits.length, e.key === "ArrowDown" ? 1 : -1)
		} else if (e.key === "Enter") {
			// Enter opens the top hit, or the one the arrows are standing on.
			e.preventDefault()
			open((hits[cursor] ?? hits[0]).id)
		}
	}

	/** Newest first, under the day it was last touched. */
	function group_by_day(list) {
		const now = new Date()
		const today = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()
		const day = 86400000
		const since = [
			["Today", today],
			["Yesterday", today - day],
			["This week", today - 6 * day],
			["This month", today - 30 * day],
		]
		const groups = new Map()
		for (const c of list) {
			const t = c.updated || 0
			const label = since.find(([, from]) => t >= from)?.[0] ?? "Earlier"
			if (!groups.has(label)) groups.set(label, [])
			groups.get(label).push(c)
		}
		return [...groups].map(([label, items]) => ({ label, items }))
	}
	$: groups = group_by_day($conversations)

	function open(id) {
		clear_search()
		close_transients()
		drop_draft()
		switch_chat(id)
		if (narrow) sidebar_open.set(false)
	}

	function start_new() {
		clear_search()
		close_transients()
		drop_draft()
		new_chat()
		if (narrow) sidebar_open.set(false)
	}

	/** **A draft belongs to the chat it was typed in.** The words in the composer
	 *  and the files waiting in its tray did not travel with you: they rode the
	 *  next send into the next chat, which is one chat's message sent to another
	 *  (`lib/attach.js`'s tray holds the chips). Leaving blanks the composer —
	 *  the same undo a failed POST does (rule 4), and the tray with it. */
	function drop_draft() {
		input = ""
		if (input_el) input_el.style.height = ""
		clear_attachments()
	}

	/** Everything that belongs to one row goes with it: the ⋯ menu, the effort
	 *  menu, the row being renamed and the row asking to be deleted. A menu left
	 *  open outlived the chat it was opened on. */
	function close_transients() {
		menu_open = false
		effort_open = false
		renaming = null
		confirming = null
	}

	// ── The header: the room's name, and the ⋯ ────────────────────────
	// The header titles the room (`docs/tavla.md` §9, P4): the name a person
	// gave it, else the first thing asked in it, else the people in it —
	// `current_title` is all three (§0: a conversation is titled by who is in
	// it, and a room the picker just started has no words to be named after).

	/** A chat exists once its first send saves — before that there is no
	 *  transcript to leave. */
	$: exportable = !!$current_id && ($transcript?.seq ?? 0) > 0

	// ── The picker (`docs/tavla.md` §9 step 4) ────────────────────────
	// Who is in this chat: the header's chips and the picker behind them. The
	// roster is auth's (`people$`, one request a session), the act is the
	// box's (`start_room` — a `PATCH` for a chat it has, the first send for one
	// it has not), and this side only holds where the panel stands.
	let picking = false
	/** `"doors"` (the drawer's compose: a tap opens) or `"ticks"` (a tap
	 *  picks a member). `Picker.svelte` holds both lists; the head says
	 *  which, so a tap that opens is never guessed at. */
	let picker_mode = "ticks"
	/** The box is being told: the picker's one button waits for its word. */
	let picking_busy = false
	/** A chat the box has not got yet: the picker starts a room instead of
	 *  adding to one. */
	$: fresh_room = ($transcript?.seq ?? 0) === 0
	/** The people besides you, as faces — a photo where auth holds one, the
	 *  mark their name draws where it does not. */
	$: faces = faces_of($room.others, $people$.list)
	/** Who the chips say is in this chat, in words — only when the header's own
	 *  line is a name rather than the people themselves, so a room is never
	 *  introduced twice (`lib/rooms.js`, `named_room`). */
	let member_names = ""
	$: member_names = named_room($transcript?.title) ? and_names($room.others) : ""
	// A room's faces want auth's photos, and the roster is one request a
	// session (`store.js`): asked the moment a room on screen holds people,
	// and never for the assistant's own chat.
	$: if ($room.others.length) load_people()

	/** Did *we* open the drawer for the panel? On a phone the picker is a
	 *  takeover, so the header's `+` has to open the drawer to show it — and when
	 *  the panel is done, the drawer it opened goes away with it. Opened from the
	 *  drawer's own compose button it was already standing, and stays. */
	let drew_drawer = false

	function open_picker() {
		drew_drawer = !$sidebar_open
		picking = true
		clear_search()
		load_people()
		// The panel lives in the drawer: opening it opens the drawer (a phone
		// keeps the chat behind a takeover, so it must).
		sidebar_open.set(true)
	}

	/** The panel is done: the drawer it had to open for itself goes back. */
	function shut_picker_drawer() {
		if (narrow && drew_drawer) sidebar_open.set(false)
		drew_drawer = false
	}

	/** The drawer's one button: the panel in its **doors** mode — the box's own
	 *  row, then the roster, then `New group` (`Picker.svelte`). Nothing about
	 *  the chat standing changes until a tap picks a door: the box's row is
	 *  today's `+ New chat` one tap further in, a person's row is their
	 *  one-to-one or a fresh draft, and only `New group` makes a new chat. */
	function open_compose() {
		picker_mode = "doors"
		picker_from = null
		open_picker()
	}

	/** The header's faces: the panel in its ticks mode, the room as it stands —
	 *  the same list that builds a room (`docs/tavla.md` §0/§9 step 4). */
	function open_room_picker() {
		picker_mode = "ticks"
		picker_from = null
		open_picker()
	}

	/** `New group`: the same list turns into the ticks, and the room it will
	 *  make is a *new* chat — the one you were in is what the ✕ stands you back
	 *  in (`picker_from`), not the empty one this makes. */
	function start_group() {
		picker_mode = "ticks"
		picker_from = $current_id
		clear_search()
		close_transients()
		drop_draft()
		new_chat()
	}

	/** A person's row is a door: their one-to-one where one exists
	 *  (`lib/rooms.js`), otherwise a fresh draft with them. **The draft is the
	 *  safe half** — `store.js`'s `start_room` holds the room on this device and
	 *  the first send carries it, so nothing is saved until you say something
	 *  and no empty room appears on anybody else's screen. */
	function pick_person(person) {
		const one = one_to_one_with($conversations, $me$, person)
		picking = false
		shut_picker_drawer()
		if (one) return open(one.id)
		clear_search()
		close_transients()
		drop_draft()
		new_chat()
		if (narrow) sidebar_open.set(false)
		start_room([person])
	}

	/** The box's own row: a fresh thread with it, exactly today's `+ New chat`
	 *  (`start_new`). **The box is a place to work, many threads** — the drawer's
	 *  list is where you continue one, and this row is where a new one begins.
	 *  In a room with people she is the member the ticks keep (`Picker.svelte`),
	 *  answering when named (`lib/rooms.js`'s `mention_hint`). */
	function pick_box() {
		picking = false
		shut_picker_drawer()
		start_new()
	}

	/** The chat the drawer's panel was started from: closing it drops the room
	 *  it made, not the chat you were in — the ✕ stands you back where you
	 *  were instead of leaving you in the empty one. */
	let picker_from = null

	function close_picker() {
		picking = false
		shut_picker_drawer()
		if (picker_from !== null) {
			switch_chat(picker_from)
			picker_from = null
		}
	}

	/** A row whose own controls are out (renaming, or asking to be deleted) is
	 *  not a door to anything: the click belongs to the row that is asking. */
	function pick_row(conv) {
		if (renaming === conv.id || confirming === conv.id) return
		open(conv.id)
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

	// ── Marking read (`docs/tavla.md` §5) ─────────────────────────────
	// The scene, and all of it: mounted and in front, ~1 s debounced, on open,
	// on every new view while in front, and on the way out. The dot itself is
	// the box's (`unread` on the sidebar's rows); this side only clears it, by
	// saying which node it rendered. **A read you did not do is worse than a dot
	// you did not clear.**
	let front = in_front()
	/** The room whose mark is still pending — flushed when you leave it. */
	let marked_id = $current_id

	$: if (front && $current_id && $transcript?.head) marks.mark($current_id, $transcript.head)
	$: if ($current_id !== marked_id) {
		if (marked_id) marks.flush(marked_id)
		marked_id = $current_id
	}

	// In front is "the window is visible and focused" — the app's one notion
	// (`notify::in_front`), read at the moment it is asked: a hidden tab, or a
	// window that lost focus, marks nothing (see the two `svelte:` handlers
	// on the template, which is where the page hears about either).
	function sync_front() {
		const was = front
		front = in_front()
		// Going out of front with a mark still owed: say it now, while it is
		// honestly a place this device rendered. Coming back marks nothing new.
		if (was && !front) marks.flush()
	}

	let menu_open = false
	/** The copy item's quiet confirmation: "" | "copied" | "failed". */
	let copy_state = ""
	let copy_timer = null
	let menu_el
	/** The effort picker, closed until the mark is asked. */
	let effort_open = false
	let effort_el

	// ── The message's own line (`MsgLine.svelte`) ───────────────────────
	/** Which message's line is open, by its place in the log — and which
	 *  conversation that place was in. **Held here, not in the message**: a
	 *  pending answer settles into its saved node and the `<article>` is rebuilt
	 *  (`turns.rs` rekeys it), so state kept in the component would close the
	 *  line under the hand that opened it. The place, not the node, because the
	 *  node is exactly what the settle changes. */
	let acts_at = null
	let acts_in = null
	$: if (acts_in !== $current_id) {
		acts_in = $current_id
		acts_at = null
	}

	function close_menu() {
		menu_open = false
	}

	/** A click anywhere else puts a menu away — either of them — and puts a
	 *  message's open line away too; the click that opens one lands inside it
	 *  and is left alone (App's own click is the *window*'s, after the
	 *  button's). */
	function on_window_click(e) {
		if (menu_open && menu_el && !menu_el.contains(e.target)) close_menu()
		if (effort_open && effort_el && !effort_el.contains(e.target)) effort_open = false
		if (acts_at !== null && !e.target?.closest?.(".msg .msg-line")) acts_at = null
	}

	/** …and so does Escape, from wherever the focus is — the picker first, the
	 *  menus behind it. */
	function on_window_keydown(e) {
		if (e.key !== "Escape") return
		if (picking) close_picker()
		else if (menu_open) close_menu()
		else if (effort_open) effort_open = false
		else if (acts_at !== null) acts_at = null
	}

	/** Picking a rung is one act: the menu goes and the box hears about it. */
	function pick_effort(level) {
		effort_open = false
		set_thinking(level)
	}

	async function copy_md() {
		clearTimeout(copy_timer)
		copy_state = (await copy_export($current_id)) ? "copied" : "failed"
		copy_timer = setTimeout(() => (copy_state = ""), 1600)
	}

	onDestroy(() => {
		clearTimeout(search_timer)
		clearTimeout(copy_timer)
		clearTimeout(tray_timer)
		// The way out of wherever we stood: whatever the scene still owes the
		// box (`docs/tavla.md` §5) goes now, before the island lets the page go.
		marks.flush()
	})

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

	// ── Who spoke, and where a name is owed ───────────────────────────────
	/** Who spoke a message, as the view shapes it: a person's line carries the
	 *  author (`docs/tavla.md` §0), the box's own carries a name and no author.
	 *  The role stays in the word so an assistant called anna does not fold into
	 *  anna's run. */
	const speaker_of = (m) =>
		`${m.role}:${m.role === "assistant" ? (m.name ?? "") : (m.author ?? m.name ?? "")}`

	/** Is this message the head of its speaker's run? A room's name belongs to
	 *  what a person said, and one name per run is where it reads — a name over
	 *  every bubble is the redundant line it was meant to replace. */
	const is_run_head = (list, i) => i === 0 || speaker_of(list[i - 1]) !== speaker_of(list[i])
</script>

<!-- A click anywhere but the menu puts it away, and so does Escape, wherever
     focus is — and the two moments the read scene has to hear about: the tab
     going away, and the window losing or regaining focus. Svelte wants these
     at the top level, so they stand before the app rather than inside it. -->
<svelte:window on:click={on_window_click} on:keydown={on_window_keydown} on:focus={sync_front} on:blur={sync_front} />
<svelte:document on:visibilitychange={sync_front} />

<!-- `tavla` is the style scope: index.scss nests everything under it, so
     the sheet can ride along into the shell without touching the chrome. -->
<main
	class="tavla"
	on:dragenter={on_dragenter}
	on:dragover={on_dragover}
	on:dragleave={on_dragleave}
	on:drop={on_drop}
>
	{#if $sidebar_open}
		{#if narrow}
			<Takeover />
			<button class="sidebar-backdrop" on:click={() => sidebar_open.set(false)} aria-label="Close the drawer"></button>
		{/if}
		<!-- The notch classes only when it stands beside the chat: a takeover
		     must not wear them (there is no gear in front of it to dodge). -->
		<aside class="sidebar" class:serration-pad={!narrow} class:drawer={narrow}>
			<div class="sidebar-top" class:notch-clear={!narrow}>
				<!-- Search first, the new chat under it: the input is the one
				     thing a hand reaches for without looking, and it stays put
				     while its answers replace the list below. -->
				<input
					class="conv-search"
					type="search"
					placeholder="Search chats"
					aria-label="Search chats"
					enterkeyhint="search"
					autocomplete="off"
					bind:value={query}
					on:input={on_search_input}
					on:keydown={search_key}
				/>
				<div class="sidebar-new">
					<!-- One button, one door: the panel takes the list's place and
					     asks *who* (`Picker.svelte`, its doors mode) — the box is
					     the panel's first row, so a chat with it is one shape among
					     the others and not a second verb of its own. -->
					<button class="compose-btn" on:click={open_compose}>+ New chat</button>
					{#if narrow}
						<button class="conv-act close" on:click={() => sidebar_open.set(false)} title="Close">✕</button>
					{/if}
				</div>
			</div>
			<nav class="conv-list">
				{#if picking}
					<!-- The picker takes the list's place, the way the search's
					     answers do: one list, one answer, nothing to close
					     afterwards but the ✕. Keyed on the mode: its ticks take the
					     room once, when they mount, and `New group` starts a new
					     chat under the doors — the ticks must begin clean. -->
					{#key picker_mode}
						<Picker
							mode={picker_mode}
							people={$people$}
							me={$me$}
							picked={$room.others}
							assistant={$assistant_name}
							assistant_in={$room.assistant}
							fresh={fresh_room}
							busy={picking_busy}
							on_confirm={confirm_picker}
							on_close={close_picker}
							on_pick={pick_person}
							on_pick_box={pick_box}
							on_group={start_group}
						/>
					{/key}
				{:else if searching}
					{#each hits as hit, i (hit.id)}
						{@const t = split(hit.title, asked)}
						{@const s = split(hit.snippet, asked)}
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
								<time class="conv-at" datetime={iso(hit.at)} title={absolute(hit.at)}>
									<PassedSince epoch_seconds={hit.at} /> ago
								</time>
							{/if}
						</div>
					{:else}
						<!-- Nothing while the answer is still coming: an empty
						     list is not the same sentence as "nothing matches". -->
						{#if answered && !search_failed}
							<p class="conv-empty">Nothing matches.</p>
						{/if}
					{/each}
					{#if answered && search_failed}
						<p class="conv-empty">Couldn't search just now.</p>
					{/if}
				{:else}
					<!-- The box has not answered the list yet (or cannot be reached):
					     "Nothing yet" is only true of an answer, and saying it before
					     one lands is how a quiet moment reads as an empty room
					     (docs/ui/plan.md §Owed, T2). -->
					{#if !$conversations.length}
						<p class="conv-empty">
							{#if $conversations_arrived}Nothing yet. Ask something.{:else}{unanswered}{/if}
						</p>
					{/if}
					{#each groups as g (g.label)}
						<h3 class="conv-group">{g.label}</h3>
						{#each g.items as conv (conv.id)}
							{@const row = row_view(conv, $me$, $current_id, front)}
							<div
								class="conv-item"
								role="button"
								tabindex="0"
								class:active={conv.id === $current_id}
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
										placeholder={conv_title(conv)}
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
										<!-- When, at the row's outer edge (`Summary.last`, §3) — the
										     same stamp a search hit carries, one way to say a time. -->
										<time class="conv-at" datetime={iso(row.at)} title={absolute(row.at)}>
											<PassedSince epoch_seconds={row.at} /> ago
										</time>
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
					{/each}
				{/if}
			</nav>
		</aside>
	{/if}

	<div class="chat-area">
		<header class="serration-pad">
			<div class="header-left notch-clear">
				<button class="ghost icon" on:click={() => sidebar_open.set(!$sidebar_open)} title="Chats">☰</button>
				<h1 title={$current_title}>{$current_title}</h1>
				<!-- Who is in this chat, and the picker's door (`docs/tavla.md`
				     §0/§9 step 4): the people besides you as faces, the box as the
				     name it answers to, and one small `+`. A one-to-one carries no
				     chips — only the `+`, which is how it becomes a room. -->
				<RoomChips
					faces={faces}
					names={member_names}
					assistant={$assistant_name}
					assistant_in={$room.assistant}
					on_add={open_room_picker}
				/>
			</div>
			<div class="header-right">
				<!-- The effort control: the level as shape, the ladder's words
				     behind the mark (`docs/ui/plan.md` §The vocabulary). How much
				     thinking a turn gets is not something anybody watches, so it is
				     not drawn at the size of something they do: one small mark —
				     three rungs, the ones the level in force climbs filled — and a
				     menu with one word per rung, the one in force ticked. The mark is
				     a real button, and the level is its name. A room the box is not
				     in has no thinking to set: there the control is not drawn at all
				     (`$room.assistant`, `docs/tavla.md` §0). -->
				{#if $room.assistant}
					<div class="effort-menu" bind:this={effort_el}>
						<button
							class="ghost icon effort-btn"
							class:changed={$thinking_changed}
							disabled={$busy}
							aria-label={effort_said($thinking)}
							title={`${effort_said($thinking)} — ` +
								($current_id
									? "reasoning effort for this conversation, on every device. Changing it mid-chat makes the model re-read the whole conversation."
									: "the reasoning effort new chats start at.")}
							aria-haspopup="menu"
							aria-expanded={effort_open}
							on:click={() => (effort_open = !effort_open)}
						>
							<span class="effort-mark" aria-hidden="true">
								{#each EFFORT_LEVELS as level, n}
									<i class:on={effort_bars($thinking) > n}></i>
								{/each}
							</span>
							<span class="effort-word" aria-hidden="true"
								>{EFFORT_WORD[$thinking] ?? $thinking}</span
							>
						</button>
						{#if effort_open}
							<div class="menu" role="menu">
								{#each EFFORT_LEVELS as level, n}
									<button
										class="menu-item effort-pick"
										role="menuitemradio"
										aria-checked={$thinking === level}
										on:click={() => pick_effort(level)}
									>
										<span class="effort-mark" aria-hidden="true">
											<i class:on={effort_bars(level) > n}></i>
										</span>
										{EFFORT_WORD[level]}
										{#if $thinking === level}<span class="tick" aria-hidden="true">✓</span>{/if}
									</button>
								{/each}
							</div>
						{/if}
					</div>
				{/if}
				{#if exportable}
					<!-- The transcript leaving the page: the file itself, and the
					     same bytes on the clipboard. Quiet until the header is
					     hovered — and standing there on a touch screen, which has no
					     hover to reveal it with. -->
					<div class="conv-menu" bind:this={menu_el}>
						<button
							class="ghost icon menu-btn"
							title="This chat"
							aria-haspopup="menu"
							aria-expanded={menu_open}
							on:click={() => (menu_open = !menu_open)}
						>⋯</button>
						{#if menu_open}
							<div class="menu" role="menu">
								<a
									class="menu-item"
									role="menuitem"
									href={export_href($current_id)}
									download={file_name($current_title)}
									on:click={close_menu}
								>Download .md</a>
								<button class="menu-item" role="menuitem" on:click={copy_md}>
									Copy .md{#if copy_state === "copied"}<span class="tick"> ✓</span>{/if}
								</button>
								{#if copy_state === "failed"}
									<p class="menu-note">Couldn't copy, select it by hand.</p>
								{/if}
							</div>
						{/if}
					</div>
				{/if}
			</div>
		</header>

		{#if $thinking_changed}
			<div class="thinking-notice">
				Thinking set to <b>{EFFORT_WORD[$thinking] ?? $thinking}</b> for this chat — the next
				reply re-reads the whole conversation, so the first token will take a while.
			</div>
		{/if}

		<section class="log" use:autoscroll={{ busy: $busy, id: $current_id }}>
			{#if !$messages.length}
				{#if $current_id && !$transcript}
					<!-- A chat is open and its view has not arrived: the ask is out
					     (or the box can't be reached), which is not the same sentence
					     as an empty chat. A new chat has no view to wait for —
					     `$current_id` null falls through to the empty state below. -->
					<div class="empty"><p>{unanswered}</p></div>
				{:else}
					<div class="empty">
						<!-- The model is named, not described: what the household calls
						     it (`models.big_name`, `assistant.name` behind it — the box
						     answers both in the `user` view, `docs/tavla.md` §0). A room
						     is people first: the box is there too, and answers when
						     named — one quiet sentence says so, and only when it is in. -->
						{#if $in_room}
							<h2>Say something to {and_names($room.others)}</h2>
							{#if $room.assistant && mention_hint($assistant_name)}
								<p>{mention_hint($assistant_name)}</p>
							{/if}
						{:else}
							<h2>Ask {called} anything</h2>
							<!-- What the box can answer, drawn rather than listed: the
							     threshold of a brand-new chat is a faint strip of the
							     answer shapes themselves — a picture, a chart, a weather
							     tile — not a sentence naming them
							     (`docs/ui/plan.md` §The vocabulary). -->
							<div class="answer-shapes" aria-hidden="true">
								<svg viewBox="0 0 24 24">
									<rect x="2.5" y="4.5" width="19" height="15" rx="2" />
									<circle cx="8.2" cy="9.6" r="1.7" />
									<path d="M4.5 17.5l4-5 3 3.2 4-5.4 4.5 7.2" />
								</svg>
								<svg viewBox="0 0 24 24">
									<path d="M3.5 19.5h17" />
									<rect x="5.5" y="13.5" width="3" height="6" rx="1" />
									<rect x="10.5" y="10" width="3" height="9.5" rx="1" />
									<rect x="15.5" y="6" width="3" height="13.5" rx="1" />
								</svg>
								<svg viewBox="0 0 24 24">
									<circle cx="8" cy="8" r="2.7" />
									<path
										d="M8 2.5v1.4M8 12.1v1.4M2.5 8h1.4M12.1 8h1.4M4.1 4.1l1 1M10.9 10.9l1 1M11.9 4.1l-1 1M5.1 10.9l-1 1"
									/>
									<path
										d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z"
										stroke-width="2.1"
										transform="translate(7.6 8.2) scale(0.66)"
									/>
								</svg>
							</div>
						{/if}
					</div>
				{/if}
			{/if}

			<!-- Keyed by the box's node — pending carries the node its save will
			     have, so the DOM survives the pending→saved swap. A ghost has no node
			     yet, and there may be several owed at once (a room offline), so each
			     stands under the id it will be retried by (`lib/sync.js`). A drop is
			     the other edge of the same key: the box replays what followed onto
			     fresh nodes (`conversation/tree.rs`), so that tail is rebuilt — which
			     is why `.msg` wears no entry animation (index.scss). -->
			{#each $messages as msg, i (msg.node ?? msg.client_id ?? "ghost")}
				{#if msg.role === "user"}
					<UserMessage
						{msg}
						run_head={is_run_head($messages, i)}
						acts={acts_at === i}
						on_acts={(open) => (acts_at = open ? i : null)}
					/>
				{:else}
					<AssistantMessage
						{msg}
						run_head={is_run_head($messages, i)}
						acts={acts_at === i}
						on_acts={(open) => (acts_at = open ? i : null)}
					/>
				{/if}
			{/each}

			{#if $error}
				<article class="msg"><div class="bubble error">{$error}</div></article>
			{/if}
		</section>

		{#if dragging > 0}
			<!-- The veil: let go anywhere on the chat and the files are in. -->
			<div class="drop-veil">Drop files to attach them</div>
		{/if}

		<footer>
			<FileChips files={$attachments} editable on_remove={unattach} />
			{#if tray_note.length}
				<!-- What the send left behind (`lib/attach.js`'s `left_behind`):
				     the chip says *failed* in the tray; this says the message
				     went without it. -->
				<p class="tray-note">
					Sent without {tray_note.join(", ")} — {tray_note.length > 1 ? "they didn't" : "it didn't"} upload.
				</p>
			{/if}
			<div class="composer-row">
				<button class="attach" title="Attach files" aria-label="Attach files" on:click={() => file_el?.click()}>📎</button>
				<textarea
					rows="1"
					placeholder="Message…"
					autocapitalize="sentences"
					bind:value={input}
					bind:this={input_el}
					use:autogrow
					on:keydown={on_keydown}
					on:paste={on_paste}
				/>
				{#if $answering}
					<button class="stop-btn" on:click={stop}>Stop</button>
				{/if}
				<button
					on:click={submit}
					disabled={(!input.trim() && !$attachments.length) || $composer_wait || $uploading}
				>Send</button>
			</div>

			<input type="file" multiple bind:this={file_el} on:change={pick_files} style="display:none" />
		</footer>
	</div>
</main>

<!-- The drawer's search and the header's ⋯: scoped here, so the rules load with
     the island and touch nothing else in the shell. Everything else in the app
     is `index.scss`'s, under `main.tavla`. -->
<style>
	/* ── The header titles the room ──────────────────────────────────── */
	main.tavla .chat-area header .header-left {
		flex: 1;
		min-width: 0;
	}

	/* ── The dot: the box's unread, cleared by the read scene ─────────── */
	main.tavla .sidebar .conv-dot {
		flex: 0 0 auto;
		width: 0.45rem;
		height: 0.45rem;
		margin: 0 0.1rem;
		border-radius: 999px;
		background: #d0a34c;
	}

	/* A long name is one line that ends in an ellipsis, not a header that
	   grows or wraps (the whole name is the h1's own `title`). */
	main.tavla .chat-area header h1 {
		min-width: 0;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	/* ── Search: the input on top, the new chat under it ─────────────── */
	main.tavla .sidebar .sidebar-top {
		flex-direction: column;
		align-items: stretch;
		gap: 0.3rem;
	}

	main.tavla .sidebar .sidebar-new {
		display: flex;
		align-items: center;
		gap: 0.35rem;
		min-width: 0;
	}

	/* One button, its own width: the label never wraps. It opens the panel in
	   its doors mode, where the box is the first row (`Picker.svelte`). */
	main.tavla .sidebar .compose-btn {
		flex: 0 0 auto;
		white-space: nowrap;
	}

	/* The row's second line: what was last said (`Summary.last`), dim under the
	   name — clipped to one line like the name itself. */
	main.tavla .sidebar .conv-preview {
		font-size: 0.75rem;
		opacity: 0.6;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	main.tavla .sidebar .conv-search {
		width: 100%;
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

	main.tavla .sidebar .conv-search:focus {
		border-color: #d0a34c;
	}

	/* A result row is a title over an excerpt, with the time beside them. */
	main.tavla .sidebar .conv-text {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 0.05rem;
	}

	main.tavla .sidebar .conv-text .conv-title {
		flex: 0 0 auto;
	}

	main.tavla .sidebar .conv-snippet {
		font-size: 0.75rem;
		opacity: 0.6;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	main.tavla .sidebar .conv-at {
		flex-shrink: 0;
		align-self: flex-start;
		font-size: 0.7rem;
		opacity: 0.5;
	}

	/* The match, wherever it is in the row. */
	main.tavla .sidebar .conv-item b {
		font-weight: 600;
		color: #d0a34c;
	}

	/* Where the arrows stand; the top hit until they move. */
	main.tavla .sidebar .conv-item.cursor {
		opacity: 1;
		background: var(--background-body, #202b38);
	}

	/* ── The header's ⋯ and its menu ─────────────────────────────────── */
	main.tavla .chat-area header .conv-menu {
		position: relative;
		display: flex;
	}

	/* Quiet until the header is hovered or something in it has focus — a touch
	   screen has no hover, so it stands there instead. */
	main.tavla .chat-area header .menu-btn {
		opacity: 0;
		transition: opacity 0.15s ease;
	}

	main.tavla .chat-area header:hover .menu-btn,
	main.tavla .chat-area header:focus-within .menu-btn,
	main.tavla .chat-area header .menu-btn[aria-expanded="true"] {
		opacity: 0.8;
	}

	@media (hover: none) {
		main.tavla .chat-area header .menu-btn {
			opacity: 0.8;
		}
	}

	main.tavla .chat-area header .menu {
		position: absolute;
		top: calc(100% + 0.3rem);
		right: 0;
		z-index: 50;
		display: flex;
		flex-direction: column;
		min-width: 9.5rem;
		padding: 0.25rem;
		background: var(--background-alt, #1a242f);
		border: 1px solid var(--border, #526980);
		border-radius: 0.4rem;
		box-shadow: 0 0.4rem 1rem rgba(0, 0, 0, 0.35);
	}

	main.tavla .chat-area header .menu-item {
		display: block;
		width: 100%;
		box-sizing: border-box;
		margin: 0;
		padding: 0.4rem 0.6rem;
		font: inherit;
		font-size: 0.85rem;
		text-align: left;
		color: inherit;
		text-decoration: none;
		background: none;
		border: none;
		border-radius: 0.25rem;
		cursor: pointer;
		opacity: 0.85;
	}

	main.tavla .chat-area header .menu-item:hover {
		opacity: 1;
		background: var(--background-body, #202b38);
	}

	main.tavla .chat-area header .tick {
		color: #d0a34c;
	}

	main.tavla .chat-area header .menu-note {
		max-width: 13rem;
		margin: 0.2rem 0.4rem 0.3rem;
		font-size: 0.72rem;
		opacity: 0.6;
	}
</style>
