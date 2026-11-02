<script>
	/**
	 * **The effort control** — the ladder's mark and its menu, wherever it
	 * stands. The owner's ruling (2026-09-28): *move the header's reasoning
	 * effort on people/group chat conversations where lyra participates into the
	 * settings.* So the control's home follows the room (`Header.svelte`,
	 * `ChatSettings.svelte` draw it; this file is the one control):
	 *
	 *   - **the box's own threads** (`lib/rooms.js::box_thread`) keep it in the
	 *     header — how much she thinks is that room's one dial, and the dial is
	 *     where you are;
	 *   - **a room with people she is in** (`$room.assistant`) wears it on its
	 *     settings screen, beside the name and her place: a group's header
	 *     carries a title, faces and the `⋯`, and a setting touched once does not
	 *     need to stand there all day;
	 *   - **a room she is not in** has no thinking to set: neither surface draws
	 *     it (`docs/tavla.md` §0).
	 *
	 * **The warning band is the header's own, and only her threads'** (the owner's
	 * ruling, 2026-09-28: *this warning shouldn't show up in people<>people
	 * conversations or group chats where lyra is only participating*): the
	 * `Thinking set to … — the next reply re-reads the whole conversation` band
	 * stands under the header where the header *is* the dial. In a room with people
	 * the same fact is carried by this control's own ink (`.changed`, the amber
	 * rungs) and its tooltip.
	 *
	 * **The level is a shape before it is a word** (`docs/ui/plan.md`
	 * §The vocabulary; rule 5). It was a `<select>` whose every option said
	 * `Thinking: …` — the same two words three times over, and the thing being
	 * chosen never drawn. Then a row of three boxes standing open: the right
	 * picture at the size of something a person watches all day, which this is
	 * not. It is one small mark — three rungs, the rungs the level in force
	 * climbs filled — with the ladder's three words behind it in a menu, the rung
	 * in force ticked (`lib/effort.js` owns the ladder and its words).
	 *
	 * The mark's own geometry is the island's (`index.scss`: `.effort-mark`,
	 * `.effort-word`, so the header and the settings screen draw the same
	 * thing); the button, its menu and the finger's larger metal are this
	 * component's, because a component that only looked right inside one host's
	 * stylesheet would be two controls wearing one name.
	 */
	import { onDestroy, onMount } from "svelte"

	import { busy, current_id, set_thinking, thinking, thinking_changed } from "./store.js"
	import { EFFORT_LEVELS, EFFORT_WORD, effort_bars, effort_said } from "./lib/effort.js"

	/** The picker, closed until the mark is asked. */
	let effort_open = false
	let effort_el
	/** Where the menu stands, in viewport pixels. **Fixed, not absolute** (the
	 *  message menus' own road, `MsgMenu.svelte` + `lib/press.js::clamp_menu`):
	 *  on a settings screen the control stands inside a *scrolling* body, and an
	 *  absolutely placed menu is clipped by the scroller's box the moment it is
	 *  taller than the room below the row — the owner's report (2026-09-28: *the
	 *  whole thing's cut off … things unaligned*). Fixed to the pane, it cannot be
	 *  clipped by anything but the window, and the numbers are the button's own
	 *  rect (`#island` starts at the viewport's origin — `contain: paint` makes it
	 *  the containing block, and it is at 0,0). The size is estimated the way the
	 *  press-menu's clamp estimates its own: three rows of 2.25rem, a quarter-rem
	 *  of padding, and the round trip of 4px the menus keep under a button. */
	const MENU_W = 9.5 * 16
	const MENU_H = EFFORT_LEVELS.length * 2.25 * 16 + 8
	let menu_at = { x: 0, y: 0 }

	/** Put the menu under the button — or over it when there is no room below —
	 *  and keep it inside the pane, right edge on the button's own. */
	function place() {
		const r = effort_el?.getBoundingClientRect?.()
		if (!r) return
		const below = r.bottom + 4
		const y = below + MENU_H <= window.innerHeight ? below : Math.max(8, r.top - MENU_H - 4)
		const x = Math.max(8, Math.min(r.right - MENU_W, window.innerWidth - MENU_W - 8))
		menu_at = { x, y }
	}

	/** A menu fixed over a body that can scroll would be left pointing at nothing:
	 *  it goes with the scroll that moved its button (`scroll` in the capture
	 *  phase, because the scroller is the settings screen's body, not the window). */
	function on_scroll() {
		if (effort_open) effort_open = false
	}

	/** Picking a rung is one act: the menu goes and the box hears about it
	 *  (`set_thinking`: a conversation's effort is a `PATCH`, a chat nobody has
	 *  saved yet carries it on its first send). */
	function pick_effort(level) {
		effort_open = false
		set_thinking(level)
	}

	/** One click opens it, and one click closes it — and while it is open the
	 *  scroll listener above is what keeps it honest. */
	function toggle() {
		if (effort_open) {
			effort_open = false
			return
		}
		place()
		effort_open = true
	}

	onMount(() => window.addEventListener("scroll", on_scroll, { capture: true, passive: true }))
	onDestroy(() => window.removeEventListener("scroll", on_scroll, true))

	/** Escape, for the host's ladder: answers whether it put something away. */
	export function escape() {
		if (!effort_open) return false
		effort_open = false
		return true
	}

	/** A click anywhere but the menu puts it away — the host hands its window
	 *  click over (`App.svelte`), whichever surface the control stands on. */
	export function click_away(e) {
		if (effort_open && effort_el && !effort_el.contains(e.target)) effort_open = false
	}

	/** The menu goes with the chat it was opened on (`App.svelte`'s
	 *  `close_transients` fan-out, through the host). */
	export function close() {
		effort_open = false
	}
</script>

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
		on:click={toggle}
	>
		<span class="effort-mark" aria-hidden="true">
			{#each EFFORT_LEVELS as level, n}
				<i class:on={effort_bars($thinking) > n}></i>
			{/each}
		</span>
		<span class="effort-word" aria-hidden="true">{EFFORT_WORD[$thinking] ?? $thinking}</span>
	</button>
	{#if effort_open}
		<div class="menu" role="menu" style="left: {menu_at.x}px; top: {menu_at.y}px">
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

<style>
	.effort-menu {
		position: relative;
		display: flex;
	}

	/* **The button is the header's own icon button, worn anywhere**: the same
	   quiet box — transparent fill, the 1px *transparent* border that is the box
	   and never a line (the owner's ask retired every button's border), the
	   house's radius and the quiet 0.8 that a hover lifts. It is spelled here
	   rather than inherited, because the settings screen is not the header and
	   the mark must read the same on both. */
	button.effort-btn {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		max-width: 100%;
		margin: 0;
		padding: 0.35rem 0.8rem;
		font: inherit;
		font-size: 0.85rem;
		line-height: 1;
		color: inherit;
		background: transparent;
		border: 1px solid transparent;
		border-radius: 0.4rem;
		cursor: pointer;
		opacity: 0.8;
	}

	button.effort-btn:hover:not(:disabled) {
		opacity: 1;
	}

	/* Effort differs from what the last request used: the next turn pays a full
	   prompt re-read upstream. **The signal is the ink, now that the box is
	   gone** (the owner's ask retired every button's border): the rungs and the
	   word go amber, at full strength — and it still says so wherever the
	   control stands. */
	button.effort-btn.changed {
		color: #d0a34c;
		opacity: 1;
	}

	/* **The menu is fixed to the pane** (its own comment in the script): anchored
	   to the button's rect, so the settings screen's scrolling body cannot clip
	   it and its right edge lands on the button's own, wherever the control
	   stands. */
	.menu {
		position: fixed;
		/* The ladder's menu level (`--z-menu`, `water.css`) — see
		   `MsgMenu.svelte`'s comment; the number is the ladder's to say. */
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

	.menu-item {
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

	.menu-item:hover {
		opacity: 1;
		background: var(--background-body, #202b38);
	}

	/* A rung in the picker: its own mark, its word, and a tick when it is the
	   one in force (`aria-checked` carries the same fact for whoever listens).
	   Two classes deep so it beats the menu's own `.menu-item` rule, whatever
	   order the stylesheets land in. */
	.menu-item.effort-pick {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}

	.menu-item.effort-pick .tick {
		margin-left: auto;
		color: #d0a34c;
	}

	/* A finger is not a mouse pointer: the same control with more metal to hit
	   — the mark that opens it, and the rows it opens onto. */
	@media (pointer: coarse) {
		button.effort-btn {
			padding: 0.5rem 0.6rem;
		}

		.menu-item.effort-pick {
			padding: 0.6rem;
		}
	}
</style>
