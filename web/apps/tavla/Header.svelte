<script>
	/**
	 * **The header** — the room's name, who is in it, the effort mark and the
	 * ⋯ — or, while selection mode is on, **the selection surface itself**.
	 *
	 * A finger has no hover to find a message's `⋯` with, so `Select messages…`
	 * turns taps into picks and the header becomes the bar: the count (a
	 * numeral, data), the marks every picked set can carry, and the `✕` out —
	 * all of them marks whose names are a title/aria-label away
	 * (`docs/ui/plan.md` §The chat's own silence).
	 *
	 * The state the App keeps (the picked keys, the mode) arrives as props; what
	 * is this surface's own — both menus, the copy's quiet confirmation, the
	 * chips' faces — lives here and goes no further. Escape and the click-away
	 * are answered to `App.svelte`, which owns the ladders: one owner of
	 * `<svelte:window>`, or Escape's priority would be registration order.
	 */
	import { onDestroy } from "svelte"
	import {
		assistant_name, busy, copy_export, current_id, current_title, load_people, open_settings,
		people$, room, set_thinking, show_list, sidebar_open, thinking, thinking_changed, transcript,
	} from "./store.js"
	import { phone } from "./lib/env.js"
	import { COPY_REFUSED } from "./lib/acts.js"
	import { EFFORT_LEVELS, EFFORT_WORD, effort_bars, effort_said } from "./lib/effort.js"
	import { href as export_href, file_name } from "./lib/export_md.js"
	import { and_names, faces_of, named_room } from "./lib/rooms.js"
	import ActIcon from "./ActIcon.svelte"
	import RefusalMark from "./RefusalMark.svelte"
	import RoomChips from "./RoomChips.svelte"

	/** Is selection mode on, and how many messages it holds? (`App.svelte`.) */
	export let selecting = false
	export let picked = 0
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
	// their name draws where it does not — the box as the name it answers to.
	// The chips are a mark (`RoomChips.svelte`): the room's people are changed
	// on its own settings screen, `Settings` in this header's `⋯` menu.
	$: faces = faces_of($room.others, $people$.list)
	/** Who the chips say is in this chat, in words — only when the header's own
	 *  line is a name rather than the people themselves, so a room is never
	 *  introduced twice (`lib/rooms.js`, `named_room`): a pair's line *is* the
	 *  person (`chat_title`), so the chips keep quiet there too. */
	let member_names = ""
	$: member_names = named_room($transcript?.title, $room.others) ? and_names($room.others) : ""
	// A room's faces want auth's photos, and the roster is one request a
	// session (`store.js`): asked the moment a room on screen holds people,
	// and never for the assistant's own chat.
	$: if ($room.others.length) load_people()

	// ── The header's two menus ────────────────────────────────────────
	/** The effort picker, closed until the mark is asked. */
	let effort_open = false
	let effort_el
	/** The transcript's own ⋯ menu. */
	let menu_open = false
	/** The copy item's quiet confirmation: "" | "copied" | "failed". */
	let copy_state = ""
	let copy_timer = null
	let menu_el

	/** Picking a rung is one act: the menu goes and the box hears about it. */
	function pick_effort(level) {
		effort_open = false
		set_thinking(level)
	}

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
		if (effort_open) {
			effort_open = false
			return true
		}
		return false
	}

	/** A click anywhere but a menu puts it away — either of them (`App.svelte`'s
	 *  window click hands it over). */
	export function click_away(e) {
		if (menu_open && menu_el && !menu_el.contains(e.target)) menu_open = false
		if (effort_open && effort_el && !effort_el.contains(e.target)) effort_open = false
	}

	/** Both menus go with the chat they were opened on (`App.svelte`'s
	 *  `close_transients` fan-out). */
	export function close_menus() {
		menu_open = false
		effort_open = false
	}

	onDestroy(() => {
		clearTimeout(copy_timer)
	})
</script>

<header class="serration-pad" class:selecting={selecting}>
	{#if selecting}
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
				on:click={on_leave}>✕</button
			>
			<span class="sel-count" aria-label={`${picked} selected`}>{picked}</span>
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
		</div>
	{:else}
	<div class="header-left">
		<button class="ghost icon" on:click={chats_or_back} title="Chats" aria-label="Chats">{$phone ? "←" : "☰"}</button>
		<h1 title={$current_title}>{$current_title}</h1>
		<!-- Who is in this chat (`docs/tavla.md` §0/§9 step 4): the people
		     besides you as faces, the box as the name it answers to. A mark,
		     not a door: the room's people are edited on its settings screen. -->
		<RoomChips
			faces={faces}
			names={member_names}
			assistant={$assistant_name}
			assistant_in={$room.assistant}
		/>
	</div>
	<div class="header-right notch-clear">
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

{#if $thinking_changed}
	<div class="thinking-notice">
		Thinking set to <b>{EFFORT_WORD[$thinking] ?? $thinking}</b> for this chat — the next
		reply re-reads the whole conversation, so the first token will take a while.
	</div>
{/if}

<style>
	/* ── The header titles the room ──────────────────────────────────── */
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

	/* Quiet until the header is hovered or something in it has focus — a touch
	   screen has no hover, so it stands there instead. */
	:global(main.tavla .chat-area) header .menu-btn {
		opacity: 0;
		transition: opacity 0.15s ease;
	}

	:global(main.tavla .chat-area) header:hover .menu-btn,
	:global(main.tavla .chat-area) header:focus-within .menu-btn,
	:global(main.tavla .chat-area) header .menu-btn[aria-expanded="true"] {
		opacity: 0.8;
	}

	@media (hover: none) {
		:global(main.tavla .chat-area) header .menu-btn {
			opacity: 0.8;
		}
	}

	:global(main.tavla .chat-area) header .menu {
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

	:global(main.tavla .chat-area) header .sel-acts {
		display: flex;
		align-items: center;
		gap: 0.15rem;
		margin-left: auto;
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