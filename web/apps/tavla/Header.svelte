<script>
	/**
	 * **The header** — the room's name, the effort mark (on the box's own
	 * threads; `Effort.svelte`) and the ⋯ — or, while selection mode is on,
	 * **the selection surface itself**.
	 *
	 * A finger has no hover to find a message's `⋯` with, so `Select messages…`
	 * turns taps into picks and the header becomes the bar: the count (a
	 * numeral, data), the marks every picked set can carry, and the `✕` out —
	 * all of them marks whose names are a title/aria-label away
	 * (`docs/ui/plan.md` §The chat's own silence).
	 *
	 * The state the App keeps (the picked keys, the mode) arrives as props; what
	 * is this surface's own — both menus, the copy's quiet confirmation — lives
	 * here and goes no further. Escape and the click-away
	 * are answered to `App.svelte`, which owns the ladders: one owner of
	 * `<svelte:window>`, or Escape's priority would be registration order.
	 */
	import { onDestroy } from "svelte"
	import {
		assistant_name, conversations, copy_export, current_id, current_title, load_people, me$,
		open_settings, people$, room, show_list, sidebar_open, thinking, thinking_changed, transcript,
	} from "./store.js"
	import { phone } from "./lib/env.js"
	import { COPY_REFUSED } from "./lib/acts.js"
	import { count_said, OFF_SCREEN } from "./lib/selection.js"
	import { EFFORT_WORD } from "./lib/effort.js"
	import { chat_face } from "./lib/face.js"
	import { href as export_href, file_name } from "./lib/export_md.js"
	import { box_thread, faces_of } from "./lib/rooms.js"
	import ActIcon from "./ActIcon.svelte"
	import Effort from "./Effort.svelte"
	import LyraMark from "./LyraMark.svelte"
	import RefusalMark from "./RefusalMark.svelte"
	import FaceStack from "@comps/FaceStack.svelte"

	/** Is selection mode on, and how many messages it holds? (`App.svelte`.) */
	export let selecting = false
	export let picked = 0
	/** How many of the picks the log is not drawing (`lib/selection.js::off_screen`):
	 *  a pick is a node key and outlives a window, so the count alone would not say
	 *  that some of them are out of sight. */
	export let off_screen = 0
	/** The acts the picked set carries (`lib/selection.js`, through the App). */
	export let acts = []
	/** A refusal in the bar, said where the act was. */
	export let said = null

	/** `Select messages…` — the mode's one door in. */
	export let on_select = () => {}
	/** The `✕` out of the mode. */
	export let on_leave = () => {}
	/** One act from the bar. */
	export let on_run = () => {}

	/** A chat exists once its first send saves — before that there is no
	 *  transcript to leave. */
	$: exportable = !!$current_id && ($transcript?.seq ?? 0) > 0

	// ── Who is in this chat (`docs/tavla.md` §0/§9 step 4) ─────────────
	// The people besides you, as faces — a photo where auth holds one, the mark
	// their name draws where it does not. **Faces alone** (the owner's ruling,
	// 2026-09-28: *faces YES, usernames no on that header*): the names this row
	// used to spell went, because the line beside it is already the room's own
	// name — the people themselves where nobody named the room
	// (`lib/rooms.js::chat_title`) — and a second spelling of them was noise.
	// The row is a mark (`FaceStack.svelte`): the room's people are changed on
	// its own settings screen, `Settings` in this header's `⋯` menu.
	$: faces = faces_of($room.others, $people$.list)
	/** **Who spoke last**, off the row the box keeps for this room
	 *  (`Summary.last.author`, `docs/tavla.md` §3; `lib/rooms.js::spoken_last` puts
	 *  them first): the same word a drawer row reads, so the header's line and the
	 *  left column agree about who spoke last — and `""` while the room is a draft
	 *  the box has not minted, where nobody has said anything yet. */
	$: last_author = $conversations.find((c) => c.id === $current_id)?.last?.author ?? ""
	// A room's faces want auth's photos, and the roster is one request a
	// session (`store.js`): asked the moment a room on screen holds people,
	// and never for the assistant's own chat.
	//
	// **A subscription, not a `$:`**: `load_people` writes `people$`, which the
	// faces row above reads. `svelte`'s scheduler sets `$$.dirty = [-1]` on the
	// line after a component's `$$.update()` runs, and only a still-`[-1]` dirty
	// array makes `make_dirty` queue it — so a store written from the update pass
	// is invisible to the component that wrote it: the roster arrived and the
	// faces stayed the ones from before it. A subscription runs outside that pass.
	const stop_people = room.subscribe((one) => {
		if (one?.others?.length) load_people()
	})

	/** **Is this chat hers** — `lib/rooms.js::box_thread` (`docs/tavla.md` §0):
	 *  you and the box, nobody else. The one chat whose name *is* her, and the gate
	 *  the two marks below share. */
	$: her_thread = box_thread($room.members, $room.assistant, $me$)

	/** **She is a participant here, not the room** (`docs/tavla.md` §0): a room
	 *  with people she is in draws her lyre dim in the right cluster — the twin of
	 *  the effort mark's gate (`Effort.svelte`: her own threads take it, people
	 *  rooms take the settings screen). A box nobody can name has nothing to
	 *  draw (an empty disc is not a face): the name is part of the answer. */
	$: lyra_here = $room.assistant && !!$assistant_name && !her_thread

	/** **The chat's own face** (`lib/face.js::chat_face`, `docs/tavla.md` §0): the
	 *  leading emoji of the name this header reads, and the name with it spliced
	 *  off — **on her own thread only**, the chat the box named itself
	 *  (`<emoji> <title>` in its own `title`), so it reads as its face (below,
	 *  where her lyre stands) plus the words, never the emoji twice; a rename
	 *  *without* an emoji is the default face again, because there is nothing to
	 *  take. A room **with people** keeps its name whole: the emoji a person put
	 *  in it stays in the words, because the mark beside them is the room's people
	 *  (`FaceStack.svelte`), and her own mark there means *she is in this room* —
	 *  a face lifted out of a group's name into that slot would say neither. */
	$: face = chat_face($current_title, her_thread)

	// ── The header's two menus ────────────────────────────────────────
	/** The effort control (`Effort.svelte`), which stands here **only on the
	 *  box's own threads** — the owner's ruling (2026-09-28): a room with people
	 *  she is in wears it on its settings screen instead. What is left here is the
	 *  component's handle: its menu is one of the transients this header answers
	 *  for (`escape`, `click_away`, `close_menus`). */
	let effort = null
	/** The transcript's own ⋯ menu. */
	let menu_open = false
	/** The copy item's quiet confirmation: "" | "copied" | "failed". */
	let copy_state = ""
	let copy_timer = null
	let menu_el

	function close_menu() {
		menu_open = false
	}

	async function copy_md() {
		clearTimeout(copy_timer)
		copy_state = (await copy_export($current_id)) ? "copied" : "failed"
		copy_timer = setTimeout(() => (copy_state = ""), 1600)
	}

	/** **The one mark on the chat's left edge, and the two things it is.** On a
	 *  desk (a fine pointer) it is the drawer's `☰`: the column folds and stands
	 *  again. On a phone (`lib/env.js`'s `phone`) it is the **back mark**: the
	 *  chat is a screen you entered, and this leaves it for the list
	 *  (`show_list`, `store/room.js` — the browser's own back takes the same
	 *  road, so the mark and the system back land the same way). */
	function chats_or_back() {
		if ($phone) show_list()
		else sidebar_open.set(!$sidebar_open)
	}

	/** Escape, wherever the focus is: the header's own transients, in the order
	 *  they stand. Answers whether it put something away — the App keeps the
	 *  ladder above this (the chat's settings screen first, the selection mode
	 *  last). */
	export function escape() {
		if (menu_open) {
			menu_open = false
			return true
		}
		return effort?.escape() ?? false
	}

	/** A click anywhere but a menu puts it away — either of them (`App.svelte`'s
	 *  window click hands it over). */
	export function click_away(e) {
		if (menu_open && menu_el && !menu_el.contains(e.target)) menu_open = false
		effort?.click_away(e)
	}

	/** The menus go with the chat they were opened on (`App.svelte`'s
	 *  `close_transients` fan-out). */
	export function close_menus() {
		menu_open = false
		effort?.close()
	}

	onDestroy(() => {
		stop_people()
		clearTimeout(copy_timer)
	})
</script>

<header class="serration-pad" class:selecting={selecting}>
	{#if selecting}
		<!-- **The header is the selection surface** (`docs/ui/plan.md`
		     §The chat's own silence, the finger's half): a finger has no
		     hover to find a message's `⋯` with, so the acts stand here — the marks
		     every picked set can carry, and **at the bar's right end the count and
		     the way out** (the owner's ask, 2026-09-28: *the message selection count
		     + X on the right, with X on the right side*): the marks are read first,
		     the numeral says how many are picked, and the `✕` — the last thing on
		     the line, where a thumb reaches on a phone — is how the mode ends. The
		     acts are marks with their names a `title` away; the bar is not a
		     sentence. -->
		<div class="sel-bar notch-clear">
			<span class="sel-acts">
				{#each acts as act (act.id)}
					<button
						class="sel-act"
						disabled={act.off}
						title={act.off && act.why ? act.why : act.said}
						aria-label={act.word}
						on:click={() => on_run(act)}
					>
						<ActIcon id={act.id} size={18} />
					</button>
				{/each}
			</span>
			{#if said}
				<RefusalMark said={said} />
			{/if}
			<span class="sel-count" aria-label={count_said(picked, off_screen)}>{picked}</span>
			{#if off_screen}
				<!-- **Some of the picks are out of sight** — a pick is a node key and
				     survives the window moving, so the count alone would claim a set the
				     reader can see. Data, not a sentence; the numeral's own name already
				     says it for a reader who cannot see this. -->
				<span class="sel-off" aria-hidden="true">{off_screen} {OFF_SCREEN}</span>
			{/if}
			<button
				class="ghost icon sel-leave"
				title="Leave selection"
				aria-label="Leave selection"
				on:click={on_leave}>✕</button
			>
		</div>
	{:else}
	<div class="header-left">
		<button class="ghost icon" on:click={chats_or_back} title="Chats" aria-label="Chats">{$phone ? "←" : "☰"}</button>
		<h1 title={$current_title}>{face.name}</h1>
		<!-- **Who is in this chat: the faces, and only the faces** (the owner's
		     ruling, 2026-09-28: *faces YES, usernames no on that header*). A room
		     reads by who is in it at a glance; the words this row used to spell —
		     and the `+` before them — are gone, and the title standing beside it is
		     the room's own name (`lib/rooms.js::chat_title`, its people where
		     nobody named it). A mark, never a door: the room's people are edited on
		     its settings screen. **She is not one of the faces** — she stands dim
		     in the right cluster, beside the `⋯` (`Header.svelte`). -->
		<FaceStack {faces} last={last_author} size={18} most={4} />
	</div>
	<div class="header-right notch-clear">
		<!-- **Her mark, dim, when she is a participant and not the room** (the
		     owner's ask, 2026-09-28: *in people<>people and group chats can we have
		     the lyra icon show up dim next to the ⋯ when she's participating
		     instead of next to all the other ppls icons*): the faces say who the
		     room is *with*, and the box is not a person in it — she is the one who
		     answers when named, so her lyre stands here beside the menu that holds
		     the room's own settings. A mark, never a door (like every other face on
		     this line), and quiet: present, not loud — and a room she is not in
		     promises nothing (`docs/tavla.md` §0).

		     **And the chat's own face stands here instead of it, on her own thread
		     and where it has one** (the owner's ruling: the emoji a self-named chat
		     wears replaces her generic mark in the drawer row *and the chat header*
		     — `lib/face.js::chat_face`). Full ink, not the lyre's whisper: this is
		     the chat, not a participant in it — and her own thread says it here,
		     where the title *is* her. Both at once is nothing either mark means,
		     so the face wins wherever there is one. -->
		{#if lyra_here || face.face}
			<span
				class="lyra-here"
				class:face={face.face}
				role="img"
				title={face.face ? $current_title : `${$assistant_name} answers here`}
				aria-label={face.face ? $current_title : `${$assistant_name} answers here`}
			>
				{#if face.face}<span class="chat-face" aria-hidden="true">{face.face}</span
					>{:else}<LyraMark size={18} />{/if}
			</span>
		{/if}
		<!-- The effort control (`Effort.svelte`: the level as shape, the ladder's
		     words behind the mark — `docs/ui/plan.md` §The vocabulary) stands in
		     this header **only on the box's own threads** (the owner's ruling,
		     2026-09-28: *move the header's reasoning effort on people/group chat
		     conversations where lyra participates into the settings*). Her own
		     thread is where the dial *is* the room, so it stays under the thumb;
		     a room with people wears it on its settings screen, beside the name
		     and her place, and a room she is not in has no thinking to set — so
		     neither surface draws it there (`docs/tavla.md` §0). The notice below
		     the header speaks either way: it reads the room's effort against the
		     effort its last turn ran with, wherever the change was made. -->
		{#if box_thread($room.members, $room.assistant, $me$)}
			<Effort bind:this={effort} />
		{/if}
		{#if exportable}
			<!-- The transcript leaving the page: the file itself, and the
			     same bytes on the clipboard. The mark *stands* — every pointer, every
			     width (the owner's ask, 2026-09-28) — because it is the one door to
			     the chat's own screen, and a door you have to hover to find is one
			     most people never open. -->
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
						<!-- **The chat's own surface, first** (the owner's ruling):
						     the room's settings — who is in it, her place among
						     them, its name, its deletion. The three below are tools on
						     its transcript, so they follow the chat itself. An opened
						     menu may name its items. The whole menu is drawn only for
						     a chat that exists (`exportable`), which is the right
						     condition for this too: a room is named, its people
						     changed and its tombstone set once the box has it. -->
						<button
							class="menu-item"
							role="menuitem"
							on:click={() => {
								close_menu()
								open_settings()
							}}>Settings</button
						>
						<!-- The finger's own road to the acts (`docs/ui/plan.md`
						     §The chat's own silence): a mode where a tap picks a
						     message and the header turns into the surface that acts
						     on the picks. An opened menu may name its items. -->
						<button class="menu-item" role="menuitem" on:click={() => { close_menu(); on_select() }}>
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
							<p class="menu-note">{COPY_REFUSED}</p>
						{/if}
					</div>
				{/if}
			</div>
		{/if}
	</div>
	{/if}
</header>

{#if $thinking_changed && box_thread($room.members, $room.assistant, $me$)}
	<!-- **The warning is the dial's own** (the owner's ruling, 2026-09-28: *this
	     warning shouldn't show up in people<>people conversations or group chats
	     where lyra is only participating*). It says the level in force differs from
	     the one the last turn ran with, and that the next reply pays a full re-read
	     — which is the header's own business only where the header *is* the dial
	     (`Effort.svelte`'s gate, the same predicate): her own threads. In a room
	     with people the effort is a setting on its settings screen, and the box
	     answers there only when named — a band across the top of a room you are
	     talking in, about a knob you did not touch, is noise. The state itself is
	     unchanged and still says so where it is read (the dial's own ink, and the
	     tooltip on it). -->
	<div class="thinking-notice">
		Thinking set to <b>{EFFORT_WORD[$thinking] ?? $thinking}</b> for this chat — the next
		reply re-reads the whole conversation, so the first token will take a while.
	</div>
{/if}

<style>
	/* ── The header titles the room ──────────────────────────────────── */
	/* **Her mark, dim** — a participant, not the room: present beside the `⋯`,
	   quiet (the owner's ask; the people the room is with are said by the
	   conversation itself, and she is not one of them — the header draws no who
	   row at all, the owner's ruling of the same day). It is a mark and not a
	   button, so it takes no hover.
	   **The 2px are the `⋯`'s own**: a mark is drawn on its centre, and the dots'
	   ink sits a touch under the middle of the button's line box, so centres that
	   agree on paper read as the lyre floating high (the owner's report,
	   2026-09-28: *it feels like the lyra icon is just a few pixels higher than
	   it*). A
	   `transform`, never a margin: layout, row height and the button's own padding
	   stay exactly as they were. */
	:global(main.tavla .chat-area) header .lyra-here {
		display: flex;
		align-items: center;
		opacity: 0.55;
		transform: translateY(2px);
	}

	/* **The chat's own face**, at full ink: a dim mark is a participant's, and
	   this one is the chat itself (`lib/face.js::split_face`). */
	:global(main.tavla .chat-area) header .lyra-here.face {
		opacity: 1;
	}

	:global(main.tavla .chat-area) header .chat-face {
		font-size: 1rem;
		line-height: 1;
	}

	:global(main.tavla .chat-area) header .header-left {
		flex: 1;
		min-width: 0;
	}

	/* A long name is one line that ends in an ellipsis, not a header that
	   grows or wraps (the whole name is the h1's own `title`). */
	:global(main.tavla .chat-area) header h1 {
		min-width: 0;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	/* ── The header's ⋯ and its menu ─────────────────────────────────── */
	:global(main.tavla .chat-area) header .conv-menu {
		position: relative;
		display: flex;
	}

	/* **Standing, at every pointer** (the owner's ask, 2026-09-28: *on desktop can
	   we not hide the ⋯ corner on the header*). It used to be quiet until the
	   header was hovered, and standing only where there is no hover to reveal it
	   with (`@media (hover: none)`) — so on a desk the one door to the chat's own
	   screen was a mark you had to find by accident. It stands now, the same 0.8
	   the touch rule gave it, on both grounds and at every width. */
	:global(main.tavla .chat-area) header .menu-btn {
		opacity: 0.8;
	}

	:global(main.tavla .chat-area) header .menu {
		position: absolute;
		top: calc(100% + 0.3rem);
		right: 0;
		/* The ladder's menu level (`--z-menu`, `water.css`): above the log's
		   furniture and the veil, under the chat's stage and the family's
		   dialog. It used to say 50, which would have painted this menu on the
		   room a picture opens. */
		z-index: var(--z-menu);
		display: flex;
		flex-direction: column;
		min-width: 9.5rem;
		padding: 0.25rem;
		background: var(--background-alt, #1a242f);
		border: 1px solid var(--border, #526980);
		border-radius: 0.4rem;
		box-shadow: 0 0.4rem 1rem rgba(0, 0, 0, 0.35);
	}

	:global(main.tavla .chat-area) header .menu-item {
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

	:global(main.tavla .chat-area) header .menu-item:hover {
		opacity: 1;
		background: var(--background-body, #202b38);
	}

	:global(main.tavla .chat-area) header .tick {
		color: #d0a34c;
	}

	:global(main.tavla .chat-area) header .menu-note {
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
	:global(main.tavla .chat-area) header .sel-bar {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		width: 100%;
		min-width: 0;
	}

	:global(main.tavla .chat-area) header .sel-count {
		font-size: 1rem;
		font-variant-numeric: tabular-nums;
		opacity: 0.9;
	}

	/* **The picks nobody can see**, beside the count (`lib/selection.js::count_said`):
	   a fact about the set, in the numeral's own dim ink and a step smaller — the
	   acts are marks on the left, and this is not one of them. */
	:global(main.tavla .chat-area) header .sel-off {
		font-size: 0.8rem;
		font-variant-numeric: tabular-nums;
		opacity: 0.6;
		white-space: nowrap;
	}

	:global(main.tavla .chat-area) header .sel-acts {
		display: flex;
		align-items: center;
		gap: 0.15rem;
		/* **The acts are the left, the count and the ✕ are the right** (the owner's
		   ask, 2026-09-28: *the message selection count + X on the right, with X on
		   the right side*): `margin-right: auto` is what holds the rest of the bar
		   at the far end, the `✕` last of all. */
		margin-right: auto;
	}

	:global(main.tavla .chat-area) header .sel-act {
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

	:global(main.tavla .chat-area) header .sel-act:hover:not(:disabled) {
		opacity: 1;
		background: var(--background-alt, #1a242f);
	}

	:global(main.tavla .chat-area) header .sel-act:disabled {
		opacity: 0.35;
		cursor: default;
	}
</style>