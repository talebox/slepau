<script>
	/**
	 * **The composer** — the draft, its tray, and the one send.
	 *
	 * The words are `input` (trimmed at the send: the box stores a markdown
	 * line), the files are `store.js`'s tray (`lib/attach.js`), and the guard
	 * that says whether a send can happen at all is `sendable` — read once here
	 * and by the Send mark, so the button and the handler can never disagree
	 * about a tray holding nothing sendable.
	 *
	 * A failed POST returns the text to the input box (rule 4) — unless
	 * something new is already being typed there; the files come back on their
	 * own (store.js). A file that never landed is **not** sent, and not silently
	 * left behind either: the message goes without it and the tray says what it
	 * went without.
	 *
	 * **What a paste is, is the household rule's** (`common/clipboard.js`, asked
	 * in `on_paste` with the chat's own guard, `lib/attach.js`'s `CHAT_BUDGET`):
	 * a file joins the tray, a path list is the shell's to read, a text too long
	 * for a chat becomes a record whose chip is the message, a text that fits is
	 * left to the browser's own paste, and a path this screen cannot read is
	 * said once — never the silent nothing a file-manager copy used to be.
	 *
	 * Leaving a chat keeps the composer: the words and the landed chips are saved
	 * under the chat's own id (`lib/draft.js`) and come back when you return to
	 * it. A draft never resurrects into another conversation, and a fresh chat —
	 * which has no id until its first send mints one — has no draft at all. That
	 * is what `drop()`, the App's handle on this component, is for: save, then
	 * blank.
	 */
	import { onDestroy, tick } from "svelte"
	import { get } from "svelte/store"
	import {
		answering,
		assistant_name,
		attach,
		attach_records,
		attachments,
		clear_attachments,
		composer_wait,
		current_id,
		people$,
		reorder_attachments,
		restore_attachments,
		send,
		stop,
		unattach,
		uploading,
	} from "./store.js"
	import { left_behind, pasted, pasted_file, sendable, give_back } from "./lib/attach.js"
	import { clear as clear_draft, draft_of, load as load_draft, save as save_draft, spent } from "./lib/draft.js"
	import { NOTICE, read_clipboard, read_pasted } from "/common/clipboard.js"
	import { read_path } from "@stores/bridge"
	import notifications from "@stores/notifications"
	import { autogrow } from "./lib/autogrow.js"
	import { KEYBOARD } from "./lib/autoscroll.js"
	import { sends_on_enter } from "./lib/env.js"
	import { face_of } from "./lib/rooms.js"
	import { REPLY_DROP, ref_of, reply_said } from "./lib/reply.js"
	import FileChips from "./FileChips.svelte"
	import LyraMark from "./LyraMark.svelte"
	import UserImg from "@comps/UserImg.svelte"
	import Attach from "./Attach.svelte"
	import MediaPicker from "./MediaPicker.svelte"
	import { insert_at } from "./lib/emoji.js"

	/** **The box's own empty thread's one line** (`lib/greeting.js`; the App
	 *  hands it in — the rule, the person, the hour and the state are all the
	 *  App's). `null` in every other state, and then this composer is the
	 *  ordinary one: the footer at the pane's foot, no mark, no words. */
	export let hello = null

	let input = ""
	let input_el
	let file_el
	/** The library picker is up (`MediaPicker.svelte`) — the attach clip's
	 *  ordinary door, whose Upload button is the file picker. */
	let picker_open = false
	/** The composer row's own width in px — the space the words have left, and
	 *  the emoji door's question (`lib/emoji.js`: a *space* question reads
	 *  width, not pointer). `0` until the row is measured is the narrow one. */
	let row_w = 0

	// ── The draft, and the chat it belongs to (`lib/draft.js`) ──────────
	/** How long a pause in the typing is before the words are kept. A draft is
	 *  a convenience; the chat is the message, and the chat waits for nothing. */
	const SAVE_DELAY = 300
	/** The conversation whose words and chips are in this box. `null` is a fresh
	 *  chat — a conversation that does not exist yet has no id to file a draft
	 *  under — and also the moment between leaving one chat and settling into
	 *  the next. */
	let bound = get(current_id)
	/** The chips this box last saw in the tray for `bound`. **`store/room.js`
	 *  blanks the tray *before* it moves `current_id`** (`switch_chat`), so at
	 *  the moment of a switch the tray in hand is already the next chat's; this
	 *  snapshot is what the leaving draft is saved from. */
	let held = get(attachments)
	/** `> 0` while this component is itself writing into the box (a restore, or
	 *  `drop()`'s blank): those writes are not the person's typing and must not
	 *  be read back as a draft. */
	let quiet = 0
	let save_timer = null
	/** A send is in flight. Its own mint (`store/turns.js` sets `current_id` to
	 *  the id a fresh chat is born with) is no switch: the box under it is still
	 *  this composer's, chip the send went without and all. */
	let sending = false

	/** Keep what the box holds under `bound`'s key — or clear the key, when
	 *  there is nothing left to keep (`lib/draft.js`'s `save`). */
	function save_now() {
		if (bound == null) return
		save_draft(bound, draft_of({ text: input, files: held }))
	}

	/** The words are kept on a pause, not on every keystroke. */
	function save_soon() {
		clearTimeout(save_timer)
		save_timer = setTimeout(() => {
			save_timer = null
			if (bound === get(current_id)) save_now()
		}, SAVE_DELAY)
	}

	/** The box as it stands, now: a debounce still waiting is not lost. */
	function flush() {
		clearTimeout(save_timer)
		save_timer = null
		if (bound === get(current_id)) save_now()
	}

	/** **Put a conversation's draft into the box**, and forget the one that was
	 *  in it. The reply reference is not part of it: it points at a message of
	 *  the chat it was made in, and dies with that chat. */
	function restore(id) {
		quiet++
		clearTimeout(save_timer)
		save_timer = null
		pending = null
		const draft = load_draft(id)
		input = draft?.text ?? ""
		if (input_el) {
			const el = input_el
			el.style.height = ""
			// Grow to the words it just took back (`lib/autogrow.js` listens for
			// `input`, and a restore is not one). **After the flush**: until the
			// box has drawn the new value, `bind:value` would hand the old one
			// back; and before `quiet` lifts, so the event is not a save.
			queueMicrotask(() => {
				if (bound === id) el.dispatchEvent(new Event("input"))
			})
		}
		held = draft?.chips ?? []
		// The tray hands back the chips it adopted — fresh keys and `ready` — so
		// the snapshot this box saves from is the *tray's*, not the stored JSON's
		// (a stored chip has no `state`, and a later save would drop it).
		held = held.length ? restore_attachments(held) : (clear_attachments(), [])
		queueMicrotask(() => quiet--)
	}

	/** **A tray change is structural** — a chip landed, one was taken back off,
	 *  or a send took the ready ones — so it is kept as soon as the task that
	 *  changed it is done. The microtask is what lets a leave finish first:
	 *  `store/room.js` blanks the tray and *then* moves `current_id`, and a blank
	 *  read as "the person emptied the tray" would save an empty draft over the
	 *  one being left. */
	const unwatch_tray = attachments.subscribe((files) => {
		queueMicrotask(() => {
			if (quiet || bound !== get(current_id)) return
			held = files
			save_now()
		})
	})

	/** **The chat moved** — a row's click, a notice's link, a delete's fallback,
	 *  a new chat. `drop()` has already saved the old draft when the App's
	 *  `left_a_chat` ran; a move that came from the store alone (`switch_chat`,
	 *  a notice) is saved here — from `held`, because the tray is blanked first.
	 *  Either way the next chat's own draft is what the box holds afterwards. */
	const unwatch_chat = current_id.subscribe((id) => {
		if (id === bound) return
		const was = bound
		bound = id
		// A send's own mint is no switch: the chat is the same one, and what the
		// send went without is still this box's (`left_behind`).
		if (sending && was == null) return
		if (was != null) save_draft(was, draft_of({ text: input, files: held }))
		restore(id)
	})

	/** **The message this draft answers, as a reference** (`lib/reply.js`): a
	 *  node key, an author and one line of the words — never a copy, so the
	 *  quoted message is not carried around or trimmed. `null` is an ordinary
	 *  message. It dies with the chat (every move into another one), and it is
	 *  not part of the saved draft (`lib/draft.js`): a reference to a message of
	 *  this chat means nothing in the next. A landed send spends it. */
	let pending = null
	/** What the chip says (`reply_said`), `null` when there is nothing to
	 *  answer: the author's name, one line of the target, and whose mark. */
	$: chip = pending ? reply_said(pending, { assistant_name: $assistant_name }) : null
	$: chip_face = chip && !chip.box && chip.author ? face_of(chip.author, $people$.list) : null

	/** The files a send left behind — chips that never landed, said under the
	 *  tray for a while after the send went without them. Silence about that
	 *  would be a lie: the message is missing something the person asked for. */
	let tray_note = []
	let tray_timer = null

	/** One rule for the mark and for the handler behind it (`lib/attach.js`). */
	$: can_send = sendable({
		text: input,
		files: $attachments,
		uploading: $uploading,
		wait: $composer_wait,
	})

	function on_files(list) {
		if (list?.length) attach(list)
	}

	function pick_files(e) {
		on_files(e.target.files)
		// Clearing it lets the same file be picked twice in a row.
		e.target.value = ""
	}

	/**
	 * **An emoji lands where the caret is** (`lib/emoji.js::insert_at`), and
	 * the caret follows it — a person tapping through the surface types
	 * left-to-right instead of finding every emoji at the end. The textarea's
	 * own selection is read before the write; the write is the composer's
	 * ordinary `input`, so `autogrow` grows the box the way a keystroke does
	 * (a programmatic write fires no `input` event, so it is asked for here).
	 */
	async function insert_emoji(emoji) {
		const el = input_el
		const { text, caret } = insert_at(input, el?.selectionStart, el?.selectionEnd, emoji)
		input = text
		await tick()
		if (!el) return
		el.setSelectionRange(caret, caret)
		el.dispatchEvent(new Event("input"))
		el.focus()
	}

	/**
	 * **A paste, through the one rule** (`common/clipboard.js`). A picture — or
	 * any file — is the tray's. A **path list** is the shell's to read (a
	 * browser page has no such power, and the rule says so once instead of
	 * nothing). A **text too long for a chat** becomes a record, and the chip is
	 * the message: the words are *not* also typed into the bubble, because the
	 * model can ask the file for its contents and a bubble that swallows a
	 * document is not a chat. A text that fits is the message: it is left to the
	 * browser's own paste (never `preventDefault`ed here).
	 */
	function on_paste(e) {
		const call = pasted(read_clipboard(e.clipboardData), {
			can_read_paths: !!read_path,
		})
		if (!call || call.action === "words") return
		e.preventDefault()
		if (call.action === "say") return notifications.add(NOTICE[call.why])
		if (call.action === "insert") return void attach_words(call.text)
		if (call.paths.length) return void attach_paths(call.paths)
		on_files(call.files)
	}

	/** **A long paste is a record and the chip is the message.** The words are
	 *  not also typed into the bubble, and they are not lost either: if the door
	 *  refuses the record they come back to the box (`give_back`) — the paste
	 *  was the person's, and a chip is not a substitute for their words. */
	async function attach_words(words) {
		const chips = await attach([pasted_file(words)])
		const back = give_back(words, chips)
		if (back) {
			input = input ? `${input}\n${back}` : back
			// The words are back in the box by nothing the browser fired: the
			// draft is what they came back to, so it is kept again.
			save_soon()
		}
	}

	/** A keystroke is the draft's (`bind:value` holds the words; this only
	 *  asks for the pause). A programmatic write — a restore, `submit`'s undo —
	 *  fires no `input` event, so the two places that write the box on purpose
	 *  ask for their own save. */
	function on_input() {
		if (quiet) return
		save_soon()
	}

	/** A pasted path list: only a shell may read one (`@stores/bridge`'s
	 *  `read_path`), what it refuses is the door's own sentence said once, and
	 *  what landed joins the tray like any other pick. */
	async function attach_paths(paths) {
		const { files, said } = await read_pasted(paths, read_path)
		if (said) notifications.addError(said)
		if (files.length) on_files(files)
	}

	async function submit() {
		const text = input.trim()
		if (!can_send) return
		// The reference rides **the message this POST carries** (`store/turns.js`
		// puts it on the body as `reply_to`): read before the input clears.
		const answers = pending?.node ?? null
		// The chat this send is for: a fresh one is minted inside `send`.
		const chat = get(current_id)
		input = ""
		if (input_el) input_el.style.height = ""
		// The mint a fresh chat's first send makes (`store/turns.js` sets
		// `current_id`) lands inside this await: the id watcher below must not read
		// it as a move into another chat.
		sending = true
		const sent = await send(text, answers)
		sending = false
		// A send the transport never answered is **not** a failure: it is queued
		// in the log, and the words are already there.
		if (sent && !sent.ok && !sent.queued && !input) {
			input = text
			save_soon()
		}
		// The reference landed (or is owed): the chip's work is done. A refusal
		// keeps it — the words come back, and so does what they answer.
		if (sent?.ok || sent?.queued) pending = null
		if (spent(sent)) {
			// **A send spends the draft** (`lib/draft.js`): the chat's key goes
			// with it — a queued message is in the log and is not a failure. A
			// fresh chat has no key (its id was minted by this send), and words
			// already typed for the *next* message are not the sent draft's to
			// clear.
			if (chat != null && !input) clear_draft(chat)
		}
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
		if (!sends_on_enter(e)) return
		e.preventDefault()
		submit()
	}

	/** **The App's handle: answer this message** (`App.svelte`'s act router, the
	 *  menu's Reply and the selection bar's). The reference is built from the
	 *  message the box holds (`lib/reply.js::ref_of`), so a long one is never
	 *  copied into the chip — only pointed at. */
	export function reply(msg) {
		pending = ref_of(msg, { assistant_name: $assistant_name })
	}

	/** The chip's `×`: put the reference back down, nothing sent. */
	function drop_reply() {
		pending = null
	}

	/** **Leaving this chat** — the App's handle (`App.svelte`'s `drop_draft`),
	 *  called *before* `switch_chat` moves `current_id` (`Sidebar.svelte`'s
	 *  `on_leave`). The draft belongs to the chat it was typed in, and it is
	 *  kept rather than thrown away (`lib/draft.js`): the words and the landed
	 *  chips are saved under this chat's own key, and only then is the box
	 *  blanked — coming back finds them (`restore`). The reply reference is not
	 *  part of it: it points at a message of this chat and goes with it. */
	export function drop() {
		held = get(attachments)
		flush()
		// The blank is this component's own writing: the tray going empty must
		// not be read back as the person emptying it (`save_now` would otherwise
		// store an empty draft over the one just saved).
		quiet++
		input = ""
		if (input_el) input_el.style.height = ""
		pending = null
		held = []
		clear_attachments()
		bound = null
		queueMicrotask(() => quiet--)
	}

	// **The boot's own**: whatever this device kept for the room it opens on.
	// (After every `let` it writes — `restore` puts the reply reference down.)
	restore(bound)

	onDestroy(() => {
		// A crossing destroys this island, not the chat: a pause still waiting on
		// the debounce is saved as it stands before the box goes.
		flush()
		clearTimeout(tray_timer)
		clearTimeout(save_timer)
		unwatch_tray()
		unwatch_chat()
	})
</script>

<footer>
	{#if hello}
		<!-- **The box's own empty thread** (`lib/greeting.js`; `docs/ui/plan.md`
		     §The chat's own silence, the owner's one amendment to it): her mark,
		     one line, and the composer under them — the whole threshold standing
		     in the middle of the pane (`.chat-area.fresh`, `index.scss`) instead
		     of the composer waiting at its foot. It stands in the composer's own
		     column because the composer is what it sits on: the order of the
		     eye, not of the box. The words are the rule's (`lib/greeting.js`),
		     handed in by the App, never this file's — and the threshold's own
		     picture stays where it was, in the log, quietly *under* the box in
		     this one state. -->
		<div class="hello">
			<LyraMark size={32} />
			<span>{hello}</span>
		</div>
	{/if}
	<!-- **The tray, above the words** (`FileChips.svelte`): the tiles *are* the
	     media — a thumbnail, a video's poster, a sound's wave, a file's family
	     glyph — and the name is the small line over each tile's foot. The strip
	     owns the composer's width from its left edge (the old chips were
	     right-aligned pills spending the row on filenames), `editable` because
	     this is the tray a file can be taken back off, and `on_move` because the
	     order it draws is the order the send carries — a drag or ←/→ writes the
	     new order into the same store a draft is saved from. -->
	<FileChips
		files={$attachments}
		editable
		on_remove={unattach}
		on_move={reorder_attachments}
	/>
	{#if chip}
		<!-- **The reply chip** — the reference above the input (`lib/reply.js`):
		     the author's mark, the author's name and one line of the message being
		     answered, clamped by CSS (`.reply-chip`, `index.scss`); a long quoted
		     message is never trimmed to fit, the preview ellipsizes. The `×` gives
		     it up (its words are the rule's, `REPLY_DROP`). -->
		<div class="reply-chip" role="group" aria-label={chip.label}>
			<span class="reply-author">
				{#if chip.box}
					<LyraMark size={14} />
				{:else if chip_face?.user}
					<UserImg size={14} user={chip_face.user} photo={chip_face.photo} />
				{/if}
				<span>{chip.author}</span>
			</span>
			<span class="preview">{chip.preview}</span>
			<button class="drop" title={REPLY_DROP} aria-label={REPLY_DROP} on:click={drop_reply}>
				<span aria-hidden="true">×</span>
			</button>
		</div>
	{/if}
	{#if tray_note.length}
		<!-- What the send left behind (`lib/attach.js`'s `left_behind`):
		     the chip says *failed* in the tray; this says the message
		     went without it. -->
		<p class="tray-note">
			Sent without {tray_note.join(", ")} — {tray_note.length > 1 ? "they didn't" : "it didn't"} upload.
		</p>
	{/if}
	<div class="composer-row" bind:clientWidth={row_w}>
		<!-- **The clip is the row's first slot, and on a narrow screen its hold
		     is the emoji door** (`Attach.svelte`: one slot, two verbs;
		     `lib/emoji.js` says why width and not pointer). Tapped it opens the
		     attach surface, whose own Upload is the file picker — and the hold's
		     swallowed click cannot open it too. -->
		<Attach on_click={() => (picker_open = true)} on_emoji={insert_emoji} width={row_w} />
		<textarea
			rows="1"
			placeholder="Message…"
			autocapitalize="sentences"
			bind:value={input}
			bind:this={input_el}
			use:autogrow
			on:input={on_input}
			on:keydown={on_keydown}
			on:paste={on_paste}
			on:focus={() => dispatchEvent(new CustomEvent(KEYBOARD))}
			on:blur={() => dispatchEvent(new CustomEvent(KEYBOARD))}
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
			disabled={!can_send}
		>
			<!-- The paper plane: the verb, drawn. -->
			<svg class="send-mark" viewBox="0 0 24 24" aria-hidden="true">
				<path d="M2 21l21-9L2 3v7l15 2-15 2v7z" />
			</svg>
		</button>
	</div>

	<input type="file" multiple bind:this={file_el} on:change={pick_files} style="display:none" />

	{#if picker_open}
		<!-- **The media picker is tavla's own surface over the shared listing
		     rules** (`MediaPicker.svelte`; `@comps/picker.js` holds the rules).
		     A chosen record becomes an attachment (`attach_records`) and the
		     surface closes; its Upload button is the composer's file door. -->
		<MediaPicker
			on_insert={(records) => {
				picker_open = false
				if (records?.length) attach_records(records)
			}}
			on_pick_files={() => file_el?.click()}
			on_close={() => (picker_open = false)}
		/>
	{/if}
</footer>
