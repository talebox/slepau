<script>
	import { tick } from "svelte"
	import { edit_user, in_room, people$, me$, room } from "./store.js"
	import { autogrow } from "./lib/autogrow.js"
	import { face_of, person_name_owed } from "./lib/rooms.js"
	import { sends_on_enter } from "./lib/env.js"
	import FileChips from "./FileChips.svelte"
	import MediaBand from "./MediaBand.svelte"
	import GutterAct from "./GutterAct.svelte"
	import MsgSlot from "./MsgSlot.svelte"
	import Clamp from "./Clamp.svelte"
	import { acts_of, line_state, mine_of, stamp_said } from "./lib/acts.js"
	import { open_pictures } from "./lib/open_pictures.js"
	import { press } from "./lib/press.js"
	/** **The speaker's own hue** (`@utils/identity`): somebody else's plate is the
	 *  pane's plate with their hue mixed in, and it has to be the hue their disc
	 *  draws — one hash, or a voice and a face disagree (`index.scss`). */
	import { hue_of } from "@utils/identity"

	export let msg
	/** Is this the head of the speaker's run — the one place in a room where the
	 *  name is owed? A name over every bubble is the redundant line it was meant
	 *  to replace (`lib/runs.js`'s `is_run_head`). */
	export let run_head = false
	/** **Does this message state its time?** Only a burst's head does
	 *  (`lib/runs.js::time_marks`) — the clock stands above the message, and a
	 *  message inside a burst draws none. */
	export let stated = true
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
	/** **How far this message's body is opened** — a step count by node key, the fold
	 *  at 0 (`App.svelte::long_steps`, `lib/long.js`) — so a settle, a re-slice or a
	 *  window cannot fold a row the reader opened. */
	export let long_step = 0
	/** A tap on this row's fold (`Clamp.svelte`'s `Show more`): the App steps this
	 *  row's key up one. */
	export let on_more = () => {}
	/** **Is this the row this device watched arrive?** — the node key the log's tail
	 *  became while it was still being written (`Log.svelte::arrived`,
	 *  `lib/long.js::arrival`). A message just sent is exactly as *in front of your
	 *  eyes* as her answer is: the ghost came back saved, and the fold waits until
	 *  something newer lands. */
	export let arrived = null
	/** **Is this conversation hers alone?** — you and the box, nobody else, and the
	 *  same of a draft with nobody named yet (`lib/rooms.js::her_chat`): the log is the
	 *  conversation being read, not a room skimmed, so **the fold stands down and the
	 *  words are drawn whole** (`lib/long.js::clampable`'s `hers`, `Clamp.svelte`). */
	export let hers = false
	/** **The jump's own expander**, handed on to the reply bar's target
	 *  (`MsgSlot.svelte` → `lib/jump.js::to_node`): a landing opens the row it lands
	 *  on, because a clamped stub is no landing. */
	export let on_expand = null

	/** The speaker's face: their photo where auth holds one, the mark their name
	 *  draws where it does not (`UserImg`), off the roster every island loads
	 *  once (`store.js`). */
	$: face = face_of(msg.author, $people$.list)

	/** **Is the speaker's name owed here?** (`lib/rooms.js::person_name_owed`): a
	 *  room's run head — a pair's messages owe nothing, and my own line owes none
	 *  of mine (the side says it). It is the same gate the name always had; what
	 *  changed is only *where* it is drawn (`MsgSlot`, in the clock's row). */
	$: owes_name =
		$in_room && !mine && run_head && person_name_owed($room.others) && !!(msg.name || msg.author)

	/** Whose message it is: mine on the right, somebody else's on the left
	 *  (`lib/acts.js`). */
	$: mine = mine_of(msg, { in_room: $in_room, me: $me$ })
	/** What the message can be asked for (`lib/acts.js`): behind the gutter
	 *  `⋯`, the right-click, and the `!` a failed send wears. */
	$: items = acts_of(msg, { in_room: $in_room, mine })
	/** The time's slot: a ghost's state mark, or nothing (`lib/acts.js`). */
	$: state = line_state(msg)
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
	data-node={msg.node ?? ""}
	style={msg.author ? `--mark-h:${hue_of(msg.author)}` : null}
	use:press={press_params}
	use:open_pictures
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
			<!-- **The mark hugs the box that is the message while the editor is
			     open**: the box stands where the message's bubble stood, so it takes
			     the bubble's corner (`index.scss`) — and it is still a real button
			     here, because the acts it opens (Copy, Reply, Delete) are about the
			     message, not about the words in the field. Send and Cancel are the
			     editor's own, and they stay the editor's own. -->
			<GutterAct
				{items}
				open={menu_open}
				say={stamp_said(msg, { in_room: $in_room, mine })}
				{on_acts}
			/>
		</div>
	{:else}
		<!-- The ghost and the saved line are one drawing: said here, not yet the
		     box's word, is a `waiting`/`failed` bubble whose time's slot wears the
		     state mark (`MsgSlot`), and a saved message is the same message with
		     the time there instead. A ghost dies the moment the save's view
		     arrives (store.js, rule 4) — or, for one the transport never carried,
		     when the queue drains it (`docs/tavla.md` §9, P8) — and the slot it
		     wore is the slot the saved message wears. -->
		<!-- **Who said it — and when, in one row** (`docs/tavla.md` §0): a name is
		     owed only where it is the one thing that tells two speakers apart
		     (`lib/rooms.js::person_name_owed`: a room's run head, once per run, never
		     my own line — the side it stands on says that, and a pair owes nothing) —
		     and where it is owed it stands **in the clock's own row** (the owner's
		     ask, 2026-09-28: *on a new message in a group chat can we have the
		     person's face/name show up in the same row as the clock*). `MsgSlot`
		     draws both: the face the speaker wears on every other surface (`face_of`),
		     the name the view gives them, and the burst's clock beside them — one
		     line for two facts. -->
		<MsgSlot
			{msg}
			{state}
			on_acts={on_acts}
			{stated}
			who={owes_name ? msg.name || msg.author : ""}
			face={msg.author ? face : null}
			expand={on_expand}
		/>
		<!-- A message can be files and no words: then it is the files. Words with
		     files are the media's caption, and the two are one block: the pictures
		     (or the strip, or the card) and what was said about them
		     (`MediaBand.svelte`). A text-only message is the same block with one
		     child, so its bubble measures exactly what it always did. -->
		{#if msg.content || msg.attachments?.length}
			<div class="band">
				{#if msg.attachments?.length}
					<div class="band-wrap">
						<MediaBand files={msg.attachments} />
					</div>
				{/if}
				{#if msg.content}
					<!-- The bubble is the words (`MsgSlot` has already drawn the
					     message's own facts, above it) — and **the fold is inside the
					     bubble**: the bubble is the message's own box, so the mark it
					     draws is held inside it like the words (the owner's ruling,
					     2026-10-07: *"lets have them all be on the inside"*). The drawing
					     is clamped, the words are not (`Clamp.svelte`, `lib/long.js`).
					     The files above it are not folded: a picture is not something to
					     hide behind a tap. -->
					<div
						class="bubble"
						class:sending={msg.ghost && !msg.queued && !msg.failed}
						class:waiting={msg.queued}
						class:failed={msg.failed}
					>
						<Clamp msg={msg} arrived={arrived} step={long_step} on_more={on_more} {hers}>
							<span class="words">{msg.content}</span>
						</Clamp>
					</div>
				{/if}
				<!-- **The mark hugs this block** — the message's own words and files:
				     it stands just outside the band's top corner on the side that faces
				     the middle of the conversation (`index.scss`, `.gutter-act`), for the
				     same reason it stands inside rather than beside the row: from the row
				     it can see only the row's edges, and the owner's mark is *next to the
				     message*. -->
				<GutterAct
					{items}
					open={menu_open}
					say={stamp_said(msg, { in_room: $in_room, mine })}
					{on_acts}
				/>
			</div>
		{:else}
			<!-- **Nothing to hug**: the band is drawn where there are words or files,
			     and a message with neither is not one this island sends
			     (`lib/attach.js::sendable` — a box of spaces sends nothing). One handed
			     to this component anyway keeps its mark, at the row's own corner
			     (`index.scss`), rather than losing it. -->
			<GutterAct
				{items}
				open={menu_open}
				say={stamp_said(msg, { in_room: $in_room, mine })}
				{on_acts}
			/>
		{/if}
	{/if}
</article>

<style>
	/* The band's own picture: a flex child that may shrink (a picture is not a
	   reason for the band to overflow its cap). */
	.band-wrap {
		min-width: 0;
	}
</style>
