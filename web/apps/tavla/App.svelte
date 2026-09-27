<script>
	import { onDestroy, onMount } from "svelte"
	import Takeover from "@comps/Takeover.svelte"
	import {
		messages, busy, error, send, stop, new_chat, switch_chat, delete_chat, rename_chat,
		conversations, conversations_arrived, current_id, sidebar_open, transcript,
		thinking, thinking_changed, set_thinking,
		attachments, uploading, attach, unattach, clear_attachments,
		search_chats, copy_export,
		room, in_room, me$, people$, load_people, start_room, current_title,
		assistant_name, composer_wait, answering, row_view, marks,
		retry, delete_message, drop_owed, send_again,
	} from "./store.js"
	import { autoscroll } from "./lib/autoscroll.js"
	import { autogrow } from "./lib/autogrow.js"
	import { left_behind } from "./lib/attach.js"
	import { touch } from "./lib/env.js"
	import { EFFORT_LEVELS, EFFORT_WORD, effort_bars, effort_said } from "./lib/effort.js"
	import { clean, latest, step, split } from "./lib/search.js"
	import { and_names, box_door, faces_of, mention_hint, named_room, one_to_one_with, NEW_CHAT, threadless } from "./lib/rooms.js"
	import { in_front } from "./lib/read.js"
	import { acts_of, mine_of, stamp_said } from "./lib/acts.js"
	import { chosen, key_of, leave, selection_acts, toggle } from "./lib/selection.js"
	import { href as export_href, file_name } from "./lib/export_md.js"
	import { absolute, iso, stamp } from "./lib/time.js"
	import { socket_status$ } from "@stores/socket"
	import UserMessage from "./UserMessage.svelte"
	import AssistantMessage from "./AssistantMessage.svelte"
	import FileChips from "./FileChips.svelte"
	import RoomChips from "./RoomChips.svelte"
	import Picker from "./Picker.svelte"
	import MsgMenu from "./MsgMenu.svelte"
	import ActIcon from "./ActIcon.svelte"
	import RefusalMark from "./RefusalMark.svelte"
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
		// The drawer's dim rows are the household's roster (`lib/rooms.js`,
		// `threadless`), and the roster is auth's, one request a session: ask it
		// as the app stands, so opening the drawer shows everyone you can talk
		// to, not only the people you already have.
		load_people()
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

	/** The roster's people you have **no thread with yet** (`lib/rooms.js`,
	 *  `threadless`): the drawer's dim doors, and how the drawer keeps its
	 *  promise that everyone you can talk to is a row. The box's own door is not
	 *  one of them — it stands whether she has threads or not (`box_door`). */
	$: doors = threadless($people$?.list, $conversations, $me$)

	/** What a not-yet-answered view says **to a screen reader and a hover**:
	 *  the ask is out, or it cannot be made. The screen itself shows a pulse,
	 *  not the sentence — only the conversation talks here
	 *  (`docs/ui/plan.md` §The chat's own silence). */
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
		// The acts belong to the message they were asked of, and the selection
		// to the chat it was made in: another conversation closes both.
		menu_at = null
		menu_said = null
		selecting = null
		sel_said = null
		editing_key = null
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
	 *  drawer's own list (`+ New group`) it was already standing, and stays. */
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

	/** The header's faces: the panel over the room as it stands — the same list
	 *  that builds a room (`docs/tavla.md` §0/§9 step 4). */
	function open_room_picker() {
		picker_from = null
		open_picker()
	}

	/** The drawer's one act on the list (`+ New group`, its row at the foot):
	 *  the panel opens in its ticks for a *fresh* room. Nothing about the chat
	 *  standing changes until a pick confirms it; the room it will make is a new
	 *  chat — the one you were in is what the ✕ stands you back in
	 *  (`picker_from`), not the empty one this path makes. */
	function start_group() {
		picking = true
		picker_from = $current_id
		clear_search()
		close_transients()
		drop_draft()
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
		close_transients()
		drop_draft()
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

	// ── The message's acts (`MsgMenu.svelte`) ───────────────────────────
	/** Which message's acts are open, by its place in the log — and which
	 *  conversation that place was in. **Held here, not in the message**: a
	 *  pending answer settles into its saved node and the `<article>` is rebuilt
	 *  (`turns.rs` rekeys it), so state kept in the component would close the
	 *  menu under the hand that opened it. The place, not the node, because the
	 *  node is exactly what the settle changes. */
	let menu_at = null
	let menu_in = null
	/** Where the menu stands, in viewport pixels: a right-click's point, a
	 *  long-press's, or under the button that asked — clamped to the window. */
	let menu_where = { x: 8, y: 8 }
	/** What the last act got when it was refused, said where the act was
	 *  (`lib/acts.js::refusal_of`) — never swallowed. */
	let menu_said = null
	$: if (menu_in !== $current_id) {
		menu_in = $current_id
		menu_at = null
		menu_said = null
	}

	/** What one message can be asked for, with the facts it needs about the
	 *  conversation (`lib/acts.js`). */
	const acts_for = (msg) =>
		msg
			? acts_of(msg, {
					in_room: $in_room,
					mine: mine_of(msg, { in_room: $in_room, me: $me$ }),
					busy: $busy,
			  })
			: []
	$: menu_msg = menu_at === null ? null : $messages[menu_at] ?? null
	$: menu_items = acts_for(menu_msg)

	/** A hand asked for a message's acts: the gutter `⋯`, a right-click, a
	 *  finger's long-press, or a state mark that needs fixing (`lib/press.js`).
	 *  The same message's mark again puts the menu away. */
	function open_acts(i, at) {
		if (menu_at === i) {
			menu_at = null
			return
		}
		const n = acts_for($messages[i]).length
		const vw = typeof window === "undefined" ? 1280 : window.innerWidth
		const vh = typeof window === "undefined" ? 800 : window.innerHeight
		menu_where = {
			x: Math.max(8, Math.min(at?.x ?? 8, vw - 220)),
			y: Math.max(8, Math.min(at?.y ?? 8, vh - (n * 2.6 * 16 + 48))),
		}
		menu_at = i
		menu_said = null
	}

	/** One act from the open menu (`lib/acts.js` carries them). It lands and the
	 *  menu goes with it — a refusal keeps it open, said in red where the act
	 *  was. */
	async function run_menu(act) {
		const msg = menu_msg
		if (!msg) return
		if (act.id === "copy") {
			try {
				await navigator.clipboard.writeText(msg.content)
				menu_at = null
			} catch {
				// A refused clipboard is said, never swallowed (the header's copy of
				// the whole transcript has said this sentence all along).
				menu_said = "Couldn't copy, select it by hand."
			}
			return
		}
		if (act.id === "retry") {
			menu_at = null
			await retry(msg)
			return
		}
		if (act.id === "again") {
			// A refused send's own `!` opens this (`lib/acts.js`): ask the box
			// again; if it says no once more, say so here.
			const refused = await send_again(msg)
			if (refused) menu_said = refused
			else menu_at = null
			return
		}
		if (act.id === "edit") {
			menu_at = null
			editing_key = key_of(msg)
			return
		}
		if (act.id === "delete") {
			// A ghost is the device's own to drop (the queue); a saved message is
			// the box's (`store.js`).
			const refused = msg.ghost ? drop_owed(msg) : await delete_message(msg)
			if (refused) menu_said = refused
			else menu_at = null
		}
	}

	// ── Selection mode (`lib/selection.js`) ─────────────────────────────
	/** The picked messages, by the key the log renders them under; `null` is
	 *  selection off. A finger has no hover to find the gutter `⋯` with, so the
	 *  header's `⋯` opens a mode instead — tap messages to pick them, and the
	 *  header becomes the selection surface. */
	let selecting = null
	let sel_in = null
	/** What a selection act got when it was refused — said in the bar, where
	 *  the act was. */
	let sel_said = null
	$: if (sel_in !== $current_id) {
		sel_in = $current_id
		selecting = null
		sel_said = null
	}
	$: picked_msgs = selecting ? chosen($messages, selecting) : []
	$: bar_acts = selecting
		? selection_acts(picked_msgs, {
				in_room: $in_room,
				mine: (m) => mine_of(m, { in_room: $in_room, me: $me$ }),
				busy: $busy,
		  })
		: []

	/** The one message the acts asked to edit (the menu's Edit, the bar's): its
	 *  own component opens the editor — the words live there. */
	let editing_key = null

	function start_selecting() {
		close_menu()
		menu_at = null
		selecting = []
		sel_said = null
	}

	function pick_key(key) {
		selecting = toggle(selecting, key)
		sel_said = null
	}

	function leave_selecting() {
		selecting = leave()
		sel_said = null
	}

	/** One act from the selection surface. It lands and the mode goes with it
	 *  (the ruling's "an act leaves when it lands"); a refusal keeps the mode
	 *  and says so where the act was. */
	async function run_selection(act) {
		const msgs = picked_msgs
		if (!msgs.length) return
		if (act.id === "copy") {
			try {
				await navigator.clipboard.writeText(msgs.map((m) => m.content).join("\n\n"))
				selecting = leave()
			} catch {
				sel_said = "Couldn't copy, select it by hand."
			}
			return
		}
		if (act.id === "retry") {
			selecting = leave()
			await retry(msgs[0])
			return
		}
		if (act.id === "edit") {
			selecting = leave()
			editing_key = key_of(msgs[0])
			return
		}
		if (act.id === "delete") {
			for (const m of msgs) {
				const refused = m.ghost ? drop_owed(m) : await delete_message(m)
				if (refused) {
					sel_said = refused
					return
				}
			}
			selecting = leave()
		}
	}

	function close_menu() {
		menu_open = false
	}

	/** A click anywhere else puts a menu away — either of them — and puts a
	 *  message's open menu away too; the click that opens one lands inside it
	 *  (or on the mark that asked) and is left alone (App's own click is the
	 *  *window*'s, after the button's). */
	function on_window_click(e) {
		if (menu_open && menu_el && !menu_el.contains(e.target)) close_menu()
		if (effort_open && effort_el && !effort_el.contains(e.target)) effort_open = false
		if (menu_at !== null && !e.target?.closest?.(".msg-menu, .gutter-act, .state-mark"))
			menu_at = null
	}

	/** …and so does Escape, from wherever the focus is — the picker first, the
	 *  menus behind it, and the selection mode last (Escape leaves it, the
	 *  ruling says; `✕` and an act that lands are the other two ways out). */
	function on_window_keydown(e) {
		if (e.key !== "Escape") return
		if (picking) close_picker()
		else if (menu_open) close_menu()
		else if (effort_open) effort_open = false
		else if (menu_at !== null) menu_at = null
		else if (selecting !== null) leave_selecting()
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
					on:keydown={search_key}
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
									{stamp(hit.at)}
								</time>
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
						<div
							class="conv-wait off"
							title="Couldn't search just now."
							role="status"
							aria-label="Couldn't search just now."
						>
							<span /><span /><span />
						</div>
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
						<div
							class="conv-wait"
							class:off={$socket_status$}
							title={unanswered}
							role="status"
							aria-label={unanswered}
						>
							<span /><span /><span />
						</div>
					{/if}
					{#each $conversations as conv (conv.id)}
						{@const row = row_view(conv, $me$, $current_id, front, $assistant_name)}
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
									<!-- When, at the row's outer edge (`Summary.last`, §3) — a
									     date, not "ago" (`docs/ui/plan.md` §The chat's own
									     silence); the absolute instant is the title. -->
									<time class="conv-at" datetime={iso(row.at)} title={absolute(row.at)}>
										{stamp(row.at)}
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
	{/if}

	<div class="chat-area">
		<header class="serration-pad" class:selecting={selecting !== null}>
			{#if selecting !== null}
				<!-- **The header is the selection surface** (`docs/ui/plan.md`
				     §The chat's own silence, the finger's half): a finger has no
				     hover to find a message's `⋯` with, so the acts stand here — the
				     count (a numeral, data), the marks every picked set can carry, and
				     the `✕` out. The acts are marks with their names a `title` away;
				     the bar is not a sentence. -->
				<div class="sel-bar notch-clear">
					<button
						class="ghost icon sel-leave"
						title="Leave selection"
						aria-label="Leave selection"
						on:click={leave_selecting}>✕</button
					>
					<span class="sel-count" aria-label={`${picked_msgs.length} selected`}>{picked_msgs.length}</span>
					<span class="sel-acts">
						{#each bar_acts as act (act.id)}
							<button
								class="sel-act"
								disabled={act.off}
								title={act.off && act.why ? act.why : act.said}
								aria-label={act.word}
								on:click={() => run_selection(act)}
							>
								<ActIcon id={act.id} size={18} />
							</button>
						{/each}
					</span>
					{#if sel_said}
						<RefusalMark said={sel_said} />
					{/if}
				</div>
			{:else}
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
								<!-- The finger's own road to the acts (`docs/ui/plan.md`
								     §The chat's own silence): a mode where a tap picks a
								     message and the header turns into the surface that acts
								     on the picks. An opened menu may name its items. -->
								<button class="menu-item" role="menuitem" on:click={start_selecting}>
									Select messages…
								</button>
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
			{/if}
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
					     (or the box can't be reached) — the same pulse the drawer
					     shows, not a sentence (`docs/ui/plan.md` §The chat's own
					     silence). A new chat has no view to wait for — `$current_id`
					     null falls through to the empty state below. -->
					<div class="empty">
						<div
							class="conv-wait"
							class:off={$socket_status$}
							title={unanswered}
							role="status"
							aria-label={unanswered}
						>
							<span /><span /><span />
						</div>
					</div>
				{:else}
					<div class="empty">
						<!-- **The only words are the conversation's** (`docs/ui/plan.md`
						     §The chat's own silence): a brand-new chat is what the box
						     can answer, drawn — a picture, a chart, a weather tile — and
						     not a sentence saying so. A room is people first; it keeps
						     its greeting, and it is a room's own sentence, not a
						     standing explanation of machinery. -->
						{#if $in_room}
							<h2>Say something to {and_names($room.others)}</h2>
							{#if $room.assistant && mention_hint($assistant_name)}
								<p>{mention_hint($assistant_name)}</p>
							{/if}
						{:else}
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
			     the other edge of the same key: the box moves the tail onto a branch
			     keeping every node key it had (`conversation/tree.rs`), so a message
			     after the dropped one is never re-mounted — which is why `.msg` wears
			     no entry animation (index.scss). -->
			{#each $messages as msg, i (msg.node ?? msg.client_id ?? "ghost")}
				{#if msg.role === "user"}
					<UserMessage
						{msg}
						run_head={is_run_head($messages, i)}
						menu_open={menu_at === i}
						on_acts={(at) => open_acts(i, at)}
						picking={selecting !== null}
						picked={selecting?.includes(key_of(msg)) ?? false}
						on_pick={() => pick_key(key_of(msg))}
						ask_edit={editing_key === key_of(msg)}
						on_edit_end={() => (editing_key = null)}
					/>
				{:else}
					<AssistantMessage
						{msg}
						run_head={is_run_head($messages, i)}
						menu_open={menu_at === i}
						on_acts={(at) => open_acts(i, at)}
						picking={selecting !== null}
						picked={selecting?.includes(key_of(msg)) ?? false}
						on_pick={() => pick_key(key_of(msg))}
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
					<!-- Stop, drawn: a square. The words are the title and the
					     aria-label (`docs/ui/plan.md` §The chat's own silence). -->
					<button class="stop-btn" title="Stop" aria-label="Stop" on:click={stop}>
						<span class="stop-mark" aria-hidden="true" />
					</button>
				{/if}
				<button
					class="send-btn"
					title="Send"
					aria-label="Send"
					on:click={submit}
					disabled={(!input.trim() && !$attachments.length) || $composer_wait || $uploading}
				>
					<!-- The paper plane: the verb, drawn. -->
					<svg class="send-mark" viewBox="0 0 24 24" aria-hidden="true">
						<path d="M2 21l21-9L2 3v7l15 2-15 2v7z" />
					</svg>
				</button>
			</div>

			<input type="file" multiple bind:this={file_el} on:change={pick_files} style="display:none" />
		</footer>
	</div>

	<!-- A message's acts, deliberately opened (`MsgMenu.svelte`): the gutter
	     `⋯`, a right-click or a long-press on the message, and the state mark
	     that needs sending again all land here. One menu for the log, placed
	     where the hand asked — the state is `App`'s, by place in the log. -->
	{#if menu_msg && menu_items.length}
		<MsgMenu
			items={menu_items}
			where={menu_where}
			say={stamp_said(menu_msg, {
				in_room: $in_room,
				mine: mine_of(menu_msg, { in_room: $in_room, me: $me$ }),
				assistant_name: $assistant_name,
			})}
			said={menu_said}
			on_run={run_menu}
		/>
	{/if}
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

	/* ── Search: the input on top ────────────────────────────────────── */

	/* The row's second line: what was last said (`Summary.last`), dim under the
	   name — clipped to one line like the name itself. */
	main.tavla .sidebar .conv-preview {
		font-size: 0.75rem;
		opacity: 0.6;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	/* A door — a person you have no thread with yet, and the box while she has
	   none: the same row, dim, with no second line and no time, so it reads as
	   an entrance and never as a chat you already have. */
	main.tavla .sidebar .conv-item.door {
		opacity: 0.5;
	}

	main.tavla .sidebar .conv-item.door:hover,
	main.tavla .sidebar .conv-item.door:focus-visible {
		opacity: 0.9;
	}

	/* The one row that is not a chat, at the list's foot: a plus in a disc where
	   the faces are, so it reads as the one thing here that makes a new list. */
	main.tavla .sidebar .conv-item.new-group {
		margin-top: auto;
		opacity: 0.65;
	}

	main.tavla .sidebar .conv-item.new-group:hover,
	main.tavla .sidebar .conv-item.new-group:focus-visible {
		opacity: 1;
	}

	main.tavla .sidebar .conv-item .group-mark {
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
	   *won't come*, and the words wait in the title. */
	main.tavla .conv-wait {
		display: flex;
		flex-direction: column;
		gap: 0.45rem;
		margin: 0.8rem 0.5rem;
	}

	main.tavla .conv-wait span {
		display: block;
		width: 100%;
		height: 0.5rem;
		border-radius: 0.25rem;
		background: var(--background-body, #202b38);
		animation: conv-pulse 1.4s ease-in-out infinite;
	}

	main.tavla .conv-wait span:nth-child(2) {
		width: 78%;
		animation-delay: 0.15s;
	}

	main.tavla .conv-wait span:nth-child(3) {
		width: 52%;
		animation-delay: 0.3s;
	}

	main.tavla .conv-wait.off span {
		animation: none;
		background: #d0a34c;
	}

	/* In the log the pulse stands where the invitation did: centred, and wide
	   enough to read as a list rather than a line. */
	main.tavla .empty .conv-wait {
		width: min(16rem, 60%);
		margin: 0;
	}

	/* "Nothing matches": a struck magnifier, its sentence in the title. */
	main.tavla .conv-mark {
		display: flex;
		justify-content: center;
		margin: 1.6rem 0.5rem;
		opacity: 0.45;
	}

	main.tavla .conv-mark svg {
		width: 1.5rem;
		height: 1.5rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.7;
		stroke-linecap: round;
	}

	main.tavla .sidebar .conv-search {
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

	/* ── The selection surface ───────────────────────────────────────── */
	/* While selection mode is on, the header *is* the acts: the count (a
	   numeral, data), the marks the picked set carries, and the ✕ out. The bar
	   is marks, not words — every mark's name is its title/aria-label
	   (`docs/ui/plan.md` §The chat's own silence). */
	main.tavla .chat-area header .sel-bar {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		width: 100%;
		min-width: 0;
	}

	main.tavla .chat-area header .sel-count {
		font-size: 1rem;
		font-variant-numeric: tabular-nums;
		opacity: 0.9;
	}

	main.tavla .chat-area header .sel-acts {
		display: flex;
		align-items: center;
		gap: 0.15rem;
		margin-left: auto;
	}

	main.tavla .chat-area header .sel-act {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 2rem;
		height: 2rem;
		margin: 0;
		padding: 0;
		border: none;
		border-radius: 0.35rem;
		background: none;
		color: inherit;
		opacity: 0.8;
		cursor: pointer;
	}

	main.tavla .chat-area header .sel-act:hover:not(:disabled) {
		opacity: 1;
		background: var(--background-alt, #1a242f);
	}

	main.tavla .chat-area header .sel-act:disabled {
		opacity: 0.35;
		cursor: default;
	}
</style>
