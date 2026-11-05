<script>
	import { onDestroy, onMount } from "svelte"
	import {
		drawn, busy, close_settings, current_id, current_title, sidebar_open,
		conversations, attach, in_room, me$, load_people, room,
		assistant_name, marks,
		retry, delete_message, drop_owed, send_again, settings_open,
		edges, held, open_window, shown_room, pop_panel,
	} from "./store.js"
	import { dropzone } from "./lib/drop.js"
	import { phone } from "./lib/env.js"
	import { screen_in } from "./lib/screens.js"
	import { greeting } from "./lib/greeting.js"
	import { clamp_menu } from "./lib/press.js"
	import { in_front, read_node } from "./lib/read.js"
	import { acts_of, mine_of, stamp_said, COPY_REFUSED } from "./lib/acts.js"
	import { chosen, key_of, leave, off_screen, selection_acts, toggle } from "./lib/selection.js"
	/** **The fold's own vocabulary** (`lib/long.js`) — with one name of its own here:
	 *  `toggle` is already the selection's (`lib/selection.js`), and one name for two
	 *  rules would be one too few. */
	import { step_of, step_to, steps } from "./lib/long.js"
	import { her_chat, pane_hue } from "./lib/rooms.js"
	import { land_link } from "./lib/landing.js"
	import { to_node } from "./lib/jump.js"
	import ChatSettings from "./ChatSettings.svelte"
	import Composer from "./Composer.svelte"
	import Gallery from "./Gallery.svelte"
	import Header from "./Header.svelte"
	import Log from "./Log.svelte"
	import Sidebar from "./Sidebar.svelte"
	import MsgMenu from "./MsgMenu.svelte"
	import ActIcon from "./ActIcon.svelte"
	import RefusalMark from "./RefusalMark.svelte"

	/** The composer, for the one call the App makes on it: keeping the draft
	 *  (`drop_draft`) when you leave the chat it was typed in. */
	let composer = null
	/** The header, for the two questions it answers about its own transients
	 *  (`escape`, `click_away`) and the fan-out that closes both its menus. */
	let header = null
	/** The drawer, `undefined` while it is shut: every call on it is `?.` (§2
	 *  trap 1) — today the one `escape()` its group picker answers. */
	let sidebar = null
	/** The chat's own settings screen (`ChatSettings.svelte`), `undefined`
	 *  while it is not standing: its `escape()` puts its delete's confirm away
	 *  before the screen itself goes. */
	let settings = null

	// ── Files (lib/attach.js holds them, lib/drop.js the drag) ─────────
	/** A drag is over the chat — the veil says "let go", and a drag ends with
	 *  a drop, a leave *or* Escape, so it is counted, not a bool. The count is
	 *  `lib/drop.js`'s; this is the veil's own copy of it. */
	let dragging = 0

	// **A coarse pointer is a phone** (`lib/env.js`, the island's one
	// predicate): the list is home and a chat is entered — the list takes the
	// screen, so the corner gear steps aside (`Sidebar.svelte`). **A fine
	// pointer is a desk at every width**: the drawer is a column beside the
	// chat, furniture, which pays the notch like everything else.
	onMount(() => {
		// The drawer's rows are the household's roster (`lib/rooms.js`,
		// `people_rows` — one row per person, always standing), and the roster is
		// auth's, one request a session: ask it as the app stands, so opening the
		// drawer shows everyone you can talk to, not only the people you already
		// have.
		load_people()
	})

	/** **A draft belongs to the chat it was typed in** — and it is kept, so
	 *  coming back to that chat finds the words and the chips again
	 *  (`lib/draft.js`, the key is the conversation's own id). `Composer.svelte`'s
	 *  `drop()` saves them under the old chat's key, then blanks the box: the
	 *  files must not travel with you either — a chip that rode the next send
	 *  into the next chat is one chat's message sent to another
	 *  (`lib/attach.js`'s tray holds the chips). A fresh chat has no id yet, and
	 *  so no draft to keep. */
	function drop_draft() {
		composer?.drop()
	}

	/** Everything that belongs to one chat goes with it: the ⋯ menu, the effort
	 *  menu, the message's acts and the selection. A menu left open outlived the
	 *  chat it was opened on; the drawer's rows carry no transients of their own
	 *  any more (a chat is named and deleted on its own settings screen). */
	function close_transients() {
		header?.close_menus()
		// The acts belong to the message they were asked of, and the selection
		// to the chat it was made in: another conversation closes both.
		menu_key = null
		menu_said = null
		selecting = null
		sel_said = null
		editing_key = null
	}

	/** Leaving a chat for another: everything that belonged to the old one goes
	 *  with it — every surface's open transients, and the composer's draft is
	 *  saved under its own id and the box blanked for the next chat. */
	function left_a_chat() {
		close_transients()
		drop_draft()
	}

	// ── Marking read (`docs/tavla.md` §5) ─────────────────────────────
	// The scene, and all of it: **the room on screen** and in front, ~1 s
	// debounced, on open, on every new view while in front, and on the way out.
	// It is `shown_room` (`lib/screens.js`), never `current_id`: on a phone the
	// list is its own screen, and a room the list merely *holds* is not one
	// anybody is looking at. The dot itself is the box's (`unread` on the
	// sidebar's rows); this side only clears it, by saying **the newest node it
	// drew** — `lib/read.js::read_node`, which is the box's newest node only
	// while the window holds the tail (a reader parked in old history marks
	// nothing at all: the watermark must not move, and a device that moved it
	// would be telling a lie). **A read you did not do is worse than a dot you
	// did not clear.**
	let front = in_front()
	/** The room whose mark is still pending — flushed when you leave it. */
	let marked_id = $shown_room

	$: if (front && $shown_room) marks.mark($shown_room, read_node($drawn, $edges))
	$: if ($shown_room !== marked_id) {
		if (marked_id) marks.flush(marked_id)
		marked_id = $shown_room
	}

	// ── A link's landing (`lib/landing.js`) ───────────────────────────
	/** The address this boot was opened on, read once: a message's link names
	 *  its room (`c=`) and the message (`n=`), and both are read by the one
	 *  landing (`lib/link.js`). `jumped` is the guard `land_link` keeps: a
	 *  boot owes **one** jump, and the log re-draws many times. It waits for
	 *  the chat to be open (a first drawn row): the jump may ask the box for
	 *  the window around the key, and that needs a room. The jump is the reply
	 *  bar's own seam (`lib/jump.js::to_node`), never a second one.
	 *
	 *  **The guard is this device's own state, and the statement only ever
	 *  *checks* it** — `$drawn` is a fresh array on every view, so a statement
	 *  that wrote its own output back would re-run, store the refusal, and
	 *  land again on the run after (`lib/landing.js`'s "Once"). */
	const opening = location.search
	let jumped = false
	$: if (
		land_link({
			search: opening,
			drawn: $drawn.length,
			jumped,
			jump: to_node,
			open: open_window,
			expand: expand_node,
		})
	)
		jumped = true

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

	// ── The message's acts (`MsgMenu.svelte`) ───────────────────────────
	/** Which message's acts are open, by its **node key** — and which
	 *  conversation that key was asked in. **Held here, not in the message**: a
	 *  pending answer settles into its saved node and the `<article>` is rebuilt
	 *  (`turns.rs` rekeys it), so state kept in the component would close the
	 *  menu under the hand that opened it. A key, never a place in the log: the
	 *  place was held for the settle, and a place is wrong the moment the log
	 *  draws a window — a slice re-numbers the rows, and the menu would stand over
	 *  a message nobody asked about. What that costs is named where it is owed: a
	 *  pending answer starts under a placeholder node (`turns.rs`), so a menu
	 *  opened on the answer *while it is still pending* closes when it settles. */
	let menu_key = null
	let menu_in = null
	/** Where the menu stands, in viewport pixels: a right-click's point, a
	 *  long-press's, or under the button that asked — clamped to the window. */
	let menu_where = { x: 8, y: 8 }
	/** What the last act got when it was refused, said where the act was
	 *  (`lib/acts.js::refusal_of`) — never swallowed. */
	let menu_said = null
	$: if (menu_in !== $current_id) {
		menu_in = $current_id
		menu_key = null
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
	$: menu_msg = menu_key === null ? null : $drawn.find((m) => key_of(m) === menu_key) ?? null
	$: menu_items = acts_for(menu_msg)

	/** A hand asked for a message's acts: the gutter `⋯`, a right-click, a
	 *  finger's long-press, or a state mark that needs fixing (`lib/press.js`).
	 *  The same message's mark again puts the menu away. The message is found by
	 *  the key the log drew it under — a place would be a different message the
	 *  moment the drawn window changes. */
	function open_acts(key, at) {
		if (menu_key === key) {
			menu_key = null
			return
		}
		const n = acts_for($drawn.find((m) => key_of(m) === key)).length
		menu_where = clamp_menu(at, n, window.innerWidth, window.innerHeight)
		menu_key = key
		menu_said = null
	}

	// ── Her work, opened (`Work.svelte`) ────────────────────────────────
	/** **Which answers have their work opened**, by node key — and which
	 *  conversation those keys were in. Held here for exactly the reason the menu
	 *  is (above): the settle rebuilds the `<article>`, and a ledger kept in the
	 *  message would shut under the hand that opened it *while she was still
	 *  working*, which is when it is worth reading. A set, not one key: several
	 *  ledgers can stand open in one log, unlike the one menu. */
	let work_keys = new Set()
	let work_in = null
	$: if (work_in !== $current_id) {
		work_in = $current_id
		work_keys = new Set()
	}

	/** A tap on a strip: open that answer's ledger, or put it away. */
	function toggle_work(key) {
		const next = new Set(work_keys)
		if (next.has(key)) next.delete(key)
		else next.add(key)
		work_keys = next
	}

	// ── **The fold on a long message** (`Clamp.svelte`, `lib/long.js`) ───
	/** **Is the chat on screen hers alone?** — you and the box, nobody else, and the
	 *  same of a draft with nobody named yet (`lib/rooms.js::her_chat`, the pane's own
	 *  predicate, which the greeting screen already lands on). **In that conversation
	 *  nothing is folded and no mark is drawn** (`lib/long.js::clampable`'s `hers`):
	 *  the log is the conversation being read, not a room being skimmed, so her answers
	 *  and my own long words are drawn whole. A room of people and a 1:1 with a person
	 *  are not it, and fold exactly as they always did. It reaches the rows by the road
	 *  every fold fact takes (`Log.svelte` on to both roles, and `Clamp.svelte`), never
	 *  by a message re-deriving who is in the conversation. */
	$: hers_alone = her_chat($room, $me$)

	/** **How far each row's body is opened**, by node key — a **step count**, the fold
	 *  at 0 (`lib/long.js::step_of`) — and which conversation those keys were asked
	 *  in. Held here for exactly the reason the menu and the ledger are (above): the
	 *  settle rebuilds the `<article>` (`turns.rs` rekeys it) and a window re-slices
	 *  the list, so a step kept in the row would fall back under the eye of the reader
	 *  who took it. A map, not one key: several long messages can stand open in one
	 *  log. */
	let long_steps = steps()
	let long_in = null
	$: if (long_in !== $current_id) {
		long_in = $current_id
		long_steps = steps()
	}

	/** A tap on a row's fold (`Clamp.svelte`'s `Show more`): **the step the clamp asked
	 *  for** — one up, or one further where that step would have left less than a
	 *  whole fold hidden (`lib/long.js::next_step`), so a tap never seats another
	 *  button over the last line or two. The log lands the act — the tap comes back
	 *  through it (`Log.svelte::more_long`, which holds the row the eye is on where it
	 *  stood). */
	function more_long(key, step) {
		long_steps = step_to(long_steps, key, step)
	}

	/** **The jump's own expander** (`lib/jump.js::to_node`, handed to the log and down
	 *  to the reply bar): a landing takes the target **one step** up — the same tap a
	 *  reader's hand makes — so the eye lands on a screenful of the words rather than
	 *  the 24rem teaser, and the reader can keep doubling from there. It steps a row
	 *  only from the fold (`step_of` > 0 means the reader already opened it) and
	 *  **never folds one**: a landing must not put back a row the reader had opened,
	 *  nor leap past the step a first tap would have taken. */
	function expand_node(key) {
		if (!key || step_of(long_steps, key) > 0) return
		long_steps = step_to(long_steps, key, 1)
	}

	/** One act from the open menu (`lib/acts.js` carries them). It lands and the
	 *  menu goes with it — a refusal keeps it open, said in red where the act
	 *  was. */
	async function run_menu(act) {
		// The menu renders only while `menu_msg` is a message (`{#if menu_msg &&
		// menu_items.length}`), so the capture is a message: no dead null guard
		// (§4). It is captured because the act awaits.
		const msg = menu_msg
		if (act.id === "copy") {
			try {
				await navigator.clipboard.writeText(msg.content)
				menu_key = null
			} catch {
				// A refused clipboard is said, never swallowed (the header's copy of
				// the whole transcript has said this sentence all along).
				menu_said = COPY_REFUSED
			}
			return
		}
		if (act.id === "reply") {
			// **The act that leaves the message** (`lib/reply.js`): the composer
			// builds the reference from the message — a reference, never a copy —
			// and sends its `node` back as `reply_to` (`store/turns.js::send`).
			menu_key = null
			composer?.reply(msg)
			return
		}
		if (act.id === "retry") {
			menu_key = null
			await retry(msg)
			return
		}
		if (act.id === "again") {
			// A refused send's own `!` opens this (`lib/acts.js`): ask the box
			// again; if it says no once more, say so here.
			const refused = await send_again(msg)
			if (refused) menu_said = refused
			else menu_key = null
			return
		}
		if (act.id === "edit") {
			menu_key = null
			editing_key = key_of(msg)
			return
		}
		if (act.id === "delete") {
			// A ghost is the device's own to drop (the queue); a saved message is
			// the box's (`store.js`).
			const refused = msg.ghost ? drop_owed(msg) : await delete_message(msg)
			if (refused) menu_said = refused
			else menu_key = null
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
	// **The picks are node keys, so they outlive the drawing**: the count is taken
	// over the messages this device **holds** (`$held` — `lib/messages.js::held_of`),
	// never over the drawn list, so a window opening around a jump does not shrink
	// the selection under the hand. What the log is *not* drawing is asked the
	// other way round (`off_screen`), and said in the bar.
	$: picked_msgs = selecting ? chosen($held, selecting) : []
	$: off_picked = selecting ? off_screen(picked_msgs, $drawn) : []
	$: bar_acts = selecting
		? selection_acts(picked_msgs, {
				in_room: $in_room,
				mine: (m) => mine_of(m, { in_room: $in_room, me: $me$ }),
				busy: $busy,
				drawn: $drawn,
		  })
		: []

	/** The one message the acts asked to edit (the menu's Edit, the bar's): its
	 *  own component opens the editor — the words live there. */
	let editing_key = null

	function start_selecting() {
		// The header's own menu closes itself on the way in (`Header.svelte`).
		menu_key = null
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
				sel_said = COPY_REFUSED
			}
			return
		}
		if (act.id === "reply") {
			// One message is its own message (`lib/selection.js`): a picked single
			// message carries Reply exactly as that message does.
			selecting = leave()
			composer?.reply(msgs[0])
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

	/** A click anywhere else puts a menu away — the header's own two, and the
	 *  effort menu on the settings screen while it stands, which answer for
	 *  themselves — and puts a message's open menu away too; the
	 *  click that opens one lands inside it (or on the mark that asked) and is
	 *  left alone (App's own click is the *window*'s, after the button's). */
	function on_window_click(e) {
		header?.click_away(e)
		settings?.click_away(e)
		if (menu_key !== null && !e.target?.closest?.(".msg-menu, .gutter-act, .state-mark"))
			menu_key = null
	}

	/** …and so does Escape, from wherever the focus is — **one owner of the
	 *  window's keydown**: the surfaces answer for their own transients (the
	 *  chat's settings screen and its delete's confirm first, then the drawer's
	 *  group picker and the header's menus), and what is left of the ladder is
	 *  the App's: the acts menu, and the selection mode last (Escape leaves it,
	 *  the ruling says; `✕` and an act that lands are the other two ways out).
	 *  A shut drawer, or a screen that is not standing, is `undefined` here and
	 *  answers nothing. */
	function on_window_keydown(e) {
		if (e.key !== "Escape") return
		// **The settings screen is the surface on top while it stands**: Escape
		// puts its effort menu away first, then its confirm, and the screen itself
		// only after that.
		if (settings?.escape()) return
		if ($settings_open) {
			close_settings()
			return
		}
		if (sidebar?.escape() || header?.escape()) return
		if (menu_key !== null) menu_key = null
		else if (selecting !== null) leave_selecting()
	}

	/** **The phone's own back**, and the one reading of a popped entry: the two
	 *  chat screens are entries (`lib/screens.js`) — the one `enter_chat` pushed
	 *  says chat, the one `open_settings` pushed says settings — and a back that
	 *  lands on anything else (the entry the app booted on, the shell's own
	 *  overlay) lands on the list, which is home. A desk's drawer is not the
	 *  browser's history at all (the bar names the room,
	 *  `store/views.js::keep_room`), so this answers a desk nothing. */
	function on_window_pop(e) {
		// **A panel is read off the entry, on every device and before the
		// screens.** A picker is drawn from the store this writes
		// (`store/panels.js`), so whatever pop arrives, the overlay is up exactly
		// while the entry under it says so — a dialog can never be left painting
		// over a screen that stood down beneath it, which is what the phone's
		// back gesture used to do to the media picker.
		pop_panel(e.state)
		if (!$phone) return
		const at = screen_in(e.state)
		settings_open.set(at === "settings")
		sidebar_open.set(at === "list")
	}

	onDestroy(() => {
		// The way out of wherever we stood: whatever the scene still owes the
		// box (`docs/tavla.md` §5) goes now, before the island lets the page go.
		// The three timers that used to be cleared here went with the surfaces
		// that own them: `search_timer` → Sidebar, `copy_timer` → Header,
		// `tray_timer` → Composer, each in its own `onDestroy`.
		marks.flush()
	})

	// ── The box's own empty thread: the one place tavla speaks ─────────────
	// **The only words are the conversation's** (`docs/ui/plan.md` §The chat's
	// own silence) — with one amendment the owner ruled for, and this is it:
	// the box's own chat, still empty, opens on her mark, a greeting and the
	// composer, standing in the middle of the pane. `lib/greeting.js` owns the
	// words and when they may be said; these two lines are only its hand-in:
	// the same condition the empty state already branches on (`!$drawn.length`,
	// no room, no chat open yet), the store's own facts, and the clock — **and
	// the box being in this room at all** (`$room.assistant`): a room of people
	// only has no greeting to give, and while the panel is picking one this is
	// what follows the ticks (the pickup, `store/room.js`), so the pane never
	// greets on behalf of a chat that is not being made. The class it feeds
	// (`.chat-area.fresh`) is the pane's own, `index.scss`'s.
	$: threshold = !$drawn.length && !$in_room && !$current_id && $room.assistant
	/** The line itself, `null` in every other state. A function of the person
	 *  and the hour and nothing else — a re-render reads the same words. */
	$: hello = threshold
		? greeting({ me: $me$, box: $assistant_name, others: $room.others.length, now: new Date() })
		: null

	// ── **Who the pane is painted after** (`docs/ui/plan.md`, the chat's own
	// ground) ─────────────────────────────────────────────────────────────
	/** The box's own flag on the sidebar row for the chat on screen
	 *  (`view.rs::Summary.named`): true only where a title was **decided** — a
	 *  rename, the picker's field, the one line a box 1:1 gave itself — and false
	 *  where the only title is `conversation::view::title`'s derivation from the
	 *  first thing said. Read off the same row `Header.svelte` reads
	 *  `last.author` from, and the transcript view does not carry it. */
	$: named_chat = $conversations.find((c) => c.id === $current_id)?.named ?? false
	/** **The pane's own hue** (`lib/rooms.js::pane_hue`): the room's colour — the
	 *  person in a pair, the name somebody gave a room, the people in a group
	 *  nobody has named — and **out of her band**, which is kept for a chat with
	 *  her alone (`@utils/identity::BOX_HUES`). **A number, never a word**: `null`
	 *  is a conversation with no name to paint at all — `New chat` (a box nobody
	 *  can name) — and the sheet's own `--h` stands then, so the ground is never a
	 *  colour that is nobody's. */
	$: ground_h = pane_hue($current_title, named_chat, $room.others, $assistant_name)
	/** …and the style it is handed in as (`index.scss`, `.chat-area`). */
	$: ground = ground_h === null ? null : `--ground-h:${ground_h}`
</script>

<!-- A click anywhere but the menu puts it away, and so does Escape, wherever
     focus is — and the two moments the read scene has to hear about: the tab
     going away, and the window losing or regaining focus. Svelte wants these
     at the top level, so they stand before the app rather than inside it. -->
<svelte:window on:click={on_window_click} on:keydown={on_window_keydown} on:popstate={on_window_pop} on:focus={sync_front} on:blur={sync_front} />
<svelte:document on:visibilitychange={sync_front} />

<!-- `tavla` is the style scope: index.scss nests everything under it, so
     the sheet can ride along into the shell without touching the chrome.
     `list-front` is the phone's list screen (`$phone && $sidebar_open`): the
     chat behind it stands down, where it is (`index.scss`). -->
<main
	class="tavla"
	class:list-front={$phone && $sidebar_open}
	class:settings-front={$settings_open}
	use:dropzone={{ on_files: attach, on_drag: (n) => (dragging = n) }}
>
	{#if $sidebar_open}
		<Sidebar bind:this={sidebar} {front} on_leave={left_a_chat} />
	{/if}

	<div
		class="chat-area"
		class:fresh={!!hello}
		style={ground}
	>
		<Header
			bind:this={header}
			{selecting}
			picked={picked_msgs.length}
			off_screen={off_picked.length}
			acts={bar_acts}
			said={sel_said}
			on_select={start_selecting}
			on_leave={leave_selecting}
			on_run={run_selection}
		/>

		<Log
			menu_key={menu_key}
			work_keys={work_keys}
			on_work={toggle_work}
			long_steps={long_steps}
			on_more={more_long}
			hers={hers_alone}
			on_expand={expand_node}
			{selecting}
			{editing_key}
			on_acts={open_acts}
			on_pick={pick_key}
			on_edit_end={() => (editing_key = null)}
		/>

		{#if dragging > 0}
			<!-- The veil: let go anywhere on the chat and the files are in. -->
			<div class="drop-veil">Drop files to attach them</div>
		{/if}

		<Composer bind:this={composer} {hello} />

		<!-- **The chat's one stage** (`Gallery.svelte`): kurji's lightbox, mounted here
		     and not inside the message that was tapped, because a picture can be opened
		     from three places in a message (the band, her own words, a call's ledger)
		     and all three mean the same tap (`lib/gallery.js`). It is the chat's own
		     layer: over the log's furniture, under the phone's drawer. -->
		<Gallery />

		{#if $settings_open}
			<!-- **The chat's own settings screen** (`ChatSettings.svelte`): a
			     screen, not a panel — it takes the pane whole, and the chat
			     stands *under* it (`main.tavla`'s sheet: `visibility`, so the
			     log's scroll and the composer's unsent draft survive the trip).
			     On a phone it is one history entry deep (`lib/screens.js`), so
			     the browser's own back lands on the chat again; on a desk it is
			     the pane, the drawer's column beside it. The header's
			     `Settings` item is its one door. -->
			<ChatSettings bind:this={settings} on_close={close_settings} />
		{/if}
		<!-- A message's acts, deliberately opened (`MsgMenu.svelte`): the gutter
		     `⋯`, a right-click or a long-press on the message, and the state mark
		     that needs sending again all land here. One menu for the log, placed
		     where the hand asked — the state is `App`'s, by the node key it was
		     asked of (`menu_key`). **Inside the pane, not beside it**: the chat is
		     its own plane (`isolation`, above), and the stage (`Gallery`) and every
		     menu are compared in it — mounted outside, this menu would be measured
		     against the pane as a whole and would paint over a room it outlived. -->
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
	</div>
</main>

