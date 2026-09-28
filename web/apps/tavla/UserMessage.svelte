<script>
	import { tick } from "svelte"
	import UserImg from "@comps/UserImg.svelte"
	import { edit_user, in_room, people$, me$, room } from "./store.js"
	import { autogrow } from "./lib/autogrow.js"
	import { face_of, person_name_owed } from "./lib/rooms.js"
	import { sends_on_enter } from "./lib/env.js"
	import FileChips from "./FileChips.svelte"
	import MediaBand from "./MediaBand.svelte"
	import GutterAct from "./GutterAct.svelte"
	import MsgSlot from "./MsgSlot.svelte"
	import { acts_of, line_state, mine_of, side_of, stamp_said } from "./lib/acts.js"
	import { press } from "./lib/press.js"

	export let msg
	/** Is this the head of the speaker's run — the one place in a room where the
	 *  name is owed? A name over every bubble is the redundant line it was meant
	 *  to replace (`lib/runs.js`'s `is_run_head`). */
	export let run_head = false
	/** Is this message's menu open? `App.svelte` holds it, by the message's
	 *  place in the log — the one state that has to outlive a settle. */
	export let menu_open = false
	/** …and this is told the anchor it was asked from: `on_acts({x, y})`. */
	export let on_acts = () => {}
	/** Selection mode (`lib/selection.js`): the header's own surface. A tap
	 *  picks; while it is on, the gutter `⋯` and the long-press step aside. */
	export let picking = false
	export let picked = false
	export let on_pick = () => {}
	/** `App.svelte` holding the one message the acts asked to edit (the menu's
	 *  Edit, the selection bar's) — the box is the message's own. */
	export let ask_edit = false
	export let on_edit_end = () => {}

	/** The speaker's face: their photo where auth holds one, the mark their name
	 *  draws where it does not (`UserImg`), off the roster every island loads
	 *  once (`store.js`). */
	$: face = face_of(msg.author, $people$.list)

	/** Whose message it is: mine on the right, somebody else's on the left
	 *  (`lib/acts.js`). */
	$: mine = mine_of(msg, { in_room: $in_room, me: $me$ })
	/** What the message can be asked for (`lib/acts.js`): behind the gutter
	 *  `⋯`, the right-click, and the `!` a failed send wears. */
	$: items = acts_of(msg, { in_room: $in_room, mine })
	/** The time's slot: a ghost's state mark, or nothing (`lib/acts.js`). */
	$: state = line_state(msg)
	$: side = side_of(msg, { in_room: $in_room, mine })
	$: press_params = { picking, on_menu: on_acts, on_pick }

	let editing = false
	let edit_text = ""
	let edit_el

	async function start_edit() {
		editing = true
		edit_text = msg.content
		await tick()
		edit_el?.focus()
	}

	// The acts' Edit reaches the box that holds the words: `App.svelte` names
	// the message, this one opens its editor.
	$: if (ask_edit && !editing) start_edit()

	function save_edit() {
		const text = edit_text
		editing = false
		on_edit_end()
		edit_user(msg, text)
	}

	function cancel_edit() {
		editing = false
		on_edit_end()
	}

	function on_keydown(e) {
		if (sends_on_enter(e)) {
			e.preventDefault()
			save_edit()
		} else if (e.key === "Escape") {
			cancel_edit()
		}
	}
</script>

<article
	class="msg user"
	class:mine
	class:other={!mine}
	class:run-head={run_head}
	class:picking
	class:picked
	data-at={msg.at ?? ""}
	use:press={press_params}
>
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
				<button class="ghost" on:click={cancel_edit}>Cancel</button>
			</div>
		</div>
	{:else}
		<!-- The ghost and the saved line are one drawing: said here, not yet the
		     box's word, is a `waiting`/`failed` bubble whose time's slot wears the
		     state mark (`MsgSlot`), and a saved message is the same message with
		     the time there instead. A ghost dies the moment the save's view
		     arrives (store.js, rule 4) — or, for one the transport never carried,
		     when the queue drains it (`docs/tavla.md` §9, P8) — and the slot it
		     wore is the slot the saved message wears. -->
		{#if $in_room && !mine && run_head && person_name_owed($room.others) && (msg.name || msg.author)}
			<!-- **Who said it** (`docs/tavla.md` §0): a name is owed only where it
			     is the one thing that tells two speakers apart (`lib/rooms.js`):
			     a conversation between two people has one voice per side, so the
			     other person's name over every run is noise. My own line needs no
			     name of mine either: the side it stands on says it. Once per run,
			     at its head: the name says whose words follow, not whose words
			     these were. -->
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
				{#if msg.attachments?.length}
					<!-- The band's own corner is the time's slot when the pictures
					     are the whole message: a picture still going up wears its
					     clock there, a refused album its `!` — a failure is never
					     silent, and a media message is not an exception. -->
					<div class="band-wrap">
						<MediaBand files={msg.attachments} />
						{#if !msg.content}
							<span class="band-slot"><MsgSlot {msg} {state} on_acts={on_acts} /></span>
						{/if}
					</div>
				{/if}
				{#if msg.content}
					<!-- The bubble carries the message's facts (`MsgSlot`): the time is
					     *placed* just outside it, on the side that faces the middle of the
					     conversation (`index.scss`, `.msg .time-slot`), and a ghost's state
					     mark stands in the flow at the last line's tail, where a thumb can
					     reach it. -->
					<div
						class="bubble"
						class:sending={msg.ghost && !msg.queued && !msg.failed}
						class:waiting={msg.queued}
						class:failed={msg.failed}
					>
						<span class="words">{msg.content}</span>
						<MsgSlot {msg} {state} on_acts={on_acts} />
					</div>
				{/if}
			</div>
		{/if}

		<GutterAct
			{items}
			{side}
			open={menu_open}
			say={stamp_said(msg, { in_room: $in_room, mine })}
			{on_acts}
		/>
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

	/* The **state** mark's slot: floated to the bubble's bottom-right corner, so
	   it rides the last line's tail and the bubble keeps the air it stands in.
	   The *time* is placed instead — no flow (`index.scss`, `.msg .time-slot`). */
	.bubble :global(.state-slot) {
		float: right;
		margin-left: 0.5rem;
	}

	/* A media-only message's slot, over the band's own corner — on a plate, so
	   a numeral reads on any picture. */
	.band-wrap {
		position: relative;
		min-width: 0;
	}

	.band-slot {
		position: absolute;
		right: 0.35rem;
		bottom: 0.35rem;
		display: flex;
		align-items: center;
		padding: 0.05rem 0.35rem;
		border-radius: 0.6rem;
		background: rgba(0, 0, 0, 0.45);
		color: #fff;
	}
</style>
