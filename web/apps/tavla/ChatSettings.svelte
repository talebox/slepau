<script>
	/**
	 * **The chat's own settings screen** (the owner's ruling, 2026-09-28): the
	 * small `+` in the header went — in the box's own chat it never made sense,
	 * and in any chat it was an indirection — and what it did lives here, on a
	 * screen of its own. It is reached from the chat header's `⋯` menu
	 * (`Settings`, `Header.svelte`; the menu's own condition is "a chat that
	 * exists", which is exactly when this screen has anything to say), and it
	 * holds what the old panel did plus what the drawer rows only ever faked:
	 *
	 *   - **who is in it** — the people, added and removed through the one
	 *     membership `PATCH` (`store/room.js::set_room`);
	 *   - **the box's place in it** — in or out (`lib/rooms.js::assistant_in`),
	 *     the panel's old `kept` tick;
	 *   - **the chat's name** — only where a name is *read*
	 *     (`lib/rooms.js::renamable`: a group, and her own threads; never a
	 *     direct channel, where the name is the person);
	 *   - **delete for everyone** — `store/room.js::delete_chat`, which used to
	 *     hang on every drawer row.
	 *
	 * **A screen, not a panel** (`lib/screens.js`'s third screen): on a phone
	 * it takes the pane whole and stands a back mark — one history entry, so
	 * the browser's own back lands on the chat again — and on a desk it *is*
	 * the pane, the drawer's column beside it. It is a surface a person
	 * deliberately opened, so it names its items (`SETTINGS_HEAD`, the field's
	 * label, the acts); **a failure is never silent** — a refused `PATCH` says
	 * its sentence where the act was, here, and the screen stays standing.
	 */
	import { onMount } from "svelte"
	import { get } from "svelte/store"

	import {
		assistant_name, current_id, delete_chat, error, load_people, me$, people$, rename_chat,
		room, set_room, transcript,
	} from "./store.js"
	import { phone } from "./lib/env.js"
	import { renamable, same_names, SETTINGS_HEAD } from "./lib/rooms.js"
	import Members from "./Members.svelte"

	/** Leaving the screen: the App's own (`store.js`'s `close_settings`), by
	 *  the back mark, Escape, or a successful act. */
	export let on_close = () => {}

	/** The ticks' own state, taken from the room as it stands when the screen
	 *  opens; the save is what makes it true for everyone. */
	let chosen = [...$room.others]
	let kept = $room.assistant
	/** The name as typed: the box's own title, the one you can give. */
	let name_text = String($transcript?.title ?? "")

	/** The room is being told, or the tombstone is (the acts wait). */
	let saving = false
	let deleting = false
	/** The delete is asking ("Delete this chat?" is the question the row used
	 *  to ask; the answer lives here now). */
	let confirming = false
	/** A refusal, said where the act was — never a silent no. */
	let saying = ""

	/** The surface itself — focused as it opens, so a keystroke lands here and
	 *  not in the composer standing invisibly under it (`visibility`, not
	 *  `display`: the draft survives the trip). */
	let root = null

	onMount(() => {
		load_people()
		// `bind:this` is set before `onMount` runs, so the surface is already here.
		root?.focus()
	})

	/** **A name field only where a name is read** (`lib/rooms.js::renamable`):
	 *  a group's name is the group's own, and the box's threads are yours
	 *  alone; a direct channel is named by the person it is with, so a field
	 *  there would write something nothing reads. */
	$: named = renamable($room.members, $me$)
	$: held = String($transcript?.title ?? "").trim()
	$: dirty =
		!same_names(chosen, $room.others) ||
		kept !== $room.assistant ||
		(named && name_text.trim() !== held)

	/** One sentence per refusal, read off the store's toast — the island's one
	 *  reading of a failed write (`store/errors.js::fail`). */
	const refused = () => get(error) ?? "Couldn't save just now."

	/** **The save is the whole room**: the people and her place through the
	 *  membership door, the name through its own (`rename_chat`) where a name
	 *  is read. A refusal stops it and stays on the screen with its sentence;
	 *  a room that landed and a name that did not says so instead of pretending
	 *  both did. */
	async function save() {
		if (saving || !dirty) return
		saving = true
		saying = ""
		const id = $current_id
		if (!same_names(chosen, $room.others) || kept !== $room.assistant) {
			const view = await set_room(id, chosen, kept)
			if (!view) {
				saying = refused()
				saving = false
				return
			}
		}
		if (named && name_text.trim() !== held) {
			const view = await rename_chat(id, name_text.trim())
			if (!view) {
				saying = refused()
				saving = false
				return
			}
		}
		saving = false
		on_close()
	}

	/** **Delete for everyone** (`store/room.js::delete_chat`): a tombstone
	 *  every member's box hears. On the way out it takes this screen with it
	 *  (the room it was about is gone) and the chat on screen falls to the next
	 *  row; a refusal keeps the screen and the confirm standing, with the
	 *  sentence beside them. */
	async function remove() {
		if (deleting) return
		deleting = true
		saying = ""
		const ok = await delete_chat($current_id)
		deleting = false
		if (!ok) saying = refused()
	}

	/** Escape, wherever the focus is: the confirm first, and the screen itself
	 *  only after it (`App.svelte` keeps the ladder above this). */
	export function escape() {
		if (!confirming) return false
		confirming = false
		return true
	}
</script>

<!-- `serration-pad` pays the phone's top the way every other surface on this
     island does; the screen is a column: a head, and a body that scrolls
     under it when a household is long. -->
<section class="settings serration-pad" tabindex="-1" bind:this={root}>
	<div class="head">
		<!-- The way out: a phone entered this screen, so its mark is the back
		     mark; a desk closed it, and `✕` is what closes things. -->
		<button
			class="ghost icon leave"
			title={$phone ? "Back to the chat" : "Close"}
			aria-label={$phone ? "Back to the chat" : "Close"}
			on:click={on_close}>{$phone ? "←" : "✕"}</button
		>
		<h2>{SETTINGS_HEAD}</h2>
	</div>

	<div class="body">
		<!-- Who is in it: the household's roster, the ticks. You are never a
		     row — you are in every room of yours, and this screen is not how
		     you leave one. -->
		<Members
			people={$people$}
			me={$me$}
			members={$room.members}
			assistant={$assistant_name}
			bind:chosen
			bind:kept
		/>

		{#if named}
			<!-- The name, where a name is read. -->
			<label class="field">
				<span class="field-word">Name</span>
				<input
					type="text"
					maxlength="80"
					autocomplete="off"
					placeholder={held}
					bind:value={name_text}
				/>
			</label>
		{/if}

		{#if saying}
			<!-- A failure is never silent: the box's own sentence, where the act
			     was. -->
			<p class="said">{saying}</p>
		{/if}

		<div class="acts">
			<button class="act save" disabled={saving || !dirty} on:click={save}>Save</button>
			{#if confirming}
				<!-- The question the drawer row used to ask (`ConvRow.svelte`),
				     asked here now, and only here. -->
				<span class="ask">Delete this chat?</span>
				<button class="act yes" disabled={deleting} on:click={remove}>Delete</button>
				<button class="act keep" disabled={deleting} on:click={() => (confirming = false)}>Keep</button>
			{:else}
				<button class="act gone" on:click={() => (confirming = true)}>Delete chat</button>
			{/if}
		</div>
	</div>
</section>

<style>
	/* **The screen over the pane**: the chat is still mounted under it (its
	   draft, its scroll), and the pane's own wallpaper shows through. It pays
	   the phone's top itself and its body scrolls: a household is as long as it
	   is. */
	.settings {
		position: absolute;
		inset: 0;
		display: flex;
		flex-direction: column;
		min-height: 0;
		width: 100%;
		max-width: 34rem;
		margin: 0 auto;
		padding-inline: 1rem;
		box-sizing: border-box;
		outline: none;
		/* The chat header's own top gap (`index.scss`), so the head is not
		   jammed against the serration on a phone. */
		--serration-gap: calc(0.6rem + env(safe-area-inset-top, 0px));
	}

	.head {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding-bottom: 0.6rem;
	}

	.head h2 {
		margin: 0;
		font-size: 1.05rem;
		font-weight: 600;
		letter-spacing: 0.03em;
		opacity: 0.9;
	}

	/* The way out, drawn like the chat header's own marks (`button.ghost.icon`
	   there — the class is the header's, so this surface carries its own copy of
	   the look): one small bordered mark, `←` on a phone and `✕` on a desk. */
	.leave {
		flex: 0 0 auto;
		margin: 0;
		padding: 0.3rem 0.5rem;
		font: inherit;
		font-size: 1rem;
		line-height: 1;
		color: inherit;
		background: transparent;
		border: 1px solid var(--border, #526980);
		border-radius: 0.4rem;
		cursor: pointer;
		opacity: 0.8;
	}

	.leave:hover {
		opacity: 1;
	}

	.body {
		display: flex;
		flex-direction: column;
		gap: 0.9rem;
		min-height: 0;
		overflow-y: auto;
		padding-bottom: 1.2rem;
	}

	.field {
		display: flex;
		align-items: center;
		gap: 0.6rem;
	}

	.field-word {
		flex: 0 0 auto;
		font-size: 0.8rem;
		opacity: 0.6;
	}

	.field input {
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

	.field input:focus {
		border-color: #d0a34c;
	}

	.said {
		margin: 0;
		font-size: 0.82rem;
		color: #e0605c;
	}

	.acts {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		flex-wrap: wrap;
	}

	.ask {
		font-size: 0.85rem;
		opacity: 0.85;
	}

	.act {
		margin: 0;
		padding: 0.4rem 0.8rem;
		font: inherit;
		font-size: 0.85rem;
		color: inherit;
		background: transparent;
		border: 1px solid var(--border, #526980);
		border-radius: 0.4rem;
		cursor: pointer;
		opacity: 0.9;
	}

	.act:hover:not(:disabled) {
		opacity: 1;
		background: var(--background-body, #202b38);
	}

	.act:disabled {
		opacity: 0.4;
		cursor: default;
	}

	.act.yes {
		color: #e0605c;
		border-color: #e0605c;
	}

	.act.gone {
		margin-left: 1.5rem;
		opacity: 0.6;
	}
</style>
