<script>
	import { tick } from "svelte"
	import UserImg from "@comps/UserImg.svelte"
	import { edit_user, in_room, people$, me$ } from "./store.js"
	import { autogrow } from "./lib/autogrow.js"
	import { face_of } from "./lib/rooms.js"
	import { touch } from "./lib/env.js"
	import FileChips from "./FileChips.svelte"
	import MediaBand from "./MediaBand.svelte"
	import MsgLine from "./MsgLine.svelte"

	export let msg
	/** Is this the head of the speaker's run — the one place in a room where the
	 *  name is owed? A name over every bubble is the redundant line it was meant
	 *  to replace (App.svelte's `is_run_head`). */
	export let run_head = false
	/** Is this message's own line open? `App.svelte` holds it, by the message's
	 *  place in the log — the one state that has to outlive a settle. */
	export let acts = false
	/** …and it is told back the state it should be: `on_acts(true|false)`. */
	export let on_acts = () => {}
	/** The speaker's face: their photo where auth holds one, the mark their name
	 *  draws where it does not (`UserImg`), off the roster every island loads
	 *  once (`store.js`). */
	$: face = face_of(msg.author, $people$.list)

	/** Whose line this is: mine on the right, somebody else's on the left. A
	 *  one-to-one is all mine, and a ghost is mine by definition — it has not
	 *  left this device yet. */
	$: mine = !$in_room || msg.ghost || !msg.author || msg.author === $me$

	let editing = false
	let edit_text = ""
	let edit_el

	async function start_edit() {
		editing = true
		edit_text = msg.content
		await tick()
		edit_el?.focus()
	}

	function save_edit() {
		const text = edit_text
		editing = false
		on_acts(false)
		edit_user(msg, text)
	}

	function on_keydown(e) {
		if (e.key === "Enter" && !e.shiftKey && !touch) {
			e.preventDefault()
			save_edit()
		} else if (e.key === "Escape") {
			editing = false
		}
	}
</script>

<article class="msg user" class:mine class:other={!mine}>
	{#if editing}
		<div class="edit-box">
			<!-- The files stay with the message: editing the words is not
			     dropping what it was asked about. -->
			<FileChips files={msg.attachments} />
			<textarea bind:value={edit_text} bind:this={edit_el} use:autogrow on:keydown={on_keydown} />
			<div class="row">
				<button on:click={save_edit} disabled={!edit_text.trim() && !msg.attachments?.length}>
					Send
				</button>
				<button class="ghost" on:click={() => (editing = false)}>Cancel</button>
			</div>
		</div>
	{:else}
		<!-- The ghost and the saved line are one drawing: said here, not yet the
		     box's word, is a `waiting`/`failed` bubble and a state word on the
		     line below (`MsgLine`), and a saved message is the same message with
		     neither. A ghost dies the moment the save's view arrives (store.js,
		     rule 4) — or, for one the transport never carried, when the queue
		     drains it (`docs/tavla.md` §9, P8) — and the line it wore is the line
		     the saved message wears. -->
		{#if $in_room && !mine && run_head && (msg.name || msg.author)}
			<!-- **Who said it** (`docs/tavla.md` §0): in a room, a line of text
			     with no speaker is a wall of unattributed words. The box's own
			     words need no face — its voice is its own — so this is a person's
			     line only, and in the assistant's own chat nobody needs telling.
			     My own line needs no name of mine either: the side it stands on
			     says it. Once per run, at its head: the name says whose words
			     follow, not whose words these were. -->
			<span class="who">
				{#if msg.author}<UserImg size={16} user={msg.author} photo={face.photo} />{/if}
				<span>{msg.name || msg.author}</span>
			</span>
		{/if}
		<!-- A message can be files and no words: then it is the files. Words with
		     files are the media's caption, and the two are one block: the pictures
		     (or the strip, or the card) and what was said about them
		     (`MediaBand.svelte`). A text-only message is the same block with one
		     child, so its bubble measures exactly what it always did. -->
		{#if msg.content || msg.attachments?.length}
			<div class="band">
				{#if msg.attachments?.length}<MediaBand files={msg.attachments} />{/if}
				{#if msg.content}
					<div
						class="bubble"
						class:sending={msg.ghost && !msg.queued && !msg.failed}
						class:waiting={msg.queued}
						class:failed={msg.failed}
					>{msg.content}</div>
				{/if}
			</div>
		{/if}

		<!-- The message's own line: what it is (a ghost's state, when it was
		     said) and the one stamp that opens what can be done with it — never
		     a hover away, never over a word (`MsgLine.svelte`). -->
		<MsgLine {msg} {mine} {acts} {on_acts} on_edit={start_edit} />
	{/if}
</article>

<style>
	/* The speaker's name, above their own words — a room's messages are
	   several people's, and a name is what tells them apart. */
	.who {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		align-self: flex-start;
		font-size: 0.72rem;
		opacity: 0.55;
	}
</style>
