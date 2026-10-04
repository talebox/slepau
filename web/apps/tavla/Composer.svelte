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
	 * Leaving a chat blanks the composer — the words and the tray belong to the
	 * chat they were typed in — which is what `drop()`, the App's handle on this
	 * component, is for.
	 */
	import { onDestroy } from "svelte"
	import {
		answering,
		assistant_name,
		attach,
		attachments,
		clear_attachments,
		composer_wait,
		people$,
		send,
		stop,
		unattach,
		uploading,
	} from "./store.js"
	import { left_behind, sendable } from "./lib/attach.js"
	import { autogrow } from "./lib/autogrow.js"
	import { sends_on_enter } from "./lib/env.js"
	import { face_of } from "./lib/rooms.js"
	import { REPLY_DROP, ref_of, reply_said } from "./lib/reply.js"
	import FileChips from "./FileChips.svelte"
	import LyraMark from "./LyraMark.svelte"
	import UserImg from "@comps/UserImg.svelte"

	/** **The box's own empty thread's one line** (`lib/greeting.js`; the App
	 *  hands it in — the rule, the person, the hour and the state are all the
	 *  App's). `null` in every other state, and then this composer is the
	 *  ordinary one: the footer at the pane's foot, no mark, no words. */
	export let hello = null

	let input = ""
	let input_el
	let file_el

	/** **The message this draft answers, as a reference** (`lib/reply.js`): a
	 *  node key, an author and one line of the words — never a copy, so the
	 *  quoted message is not carried around or trimmed. `null` is an ordinary
	 *  message. It dies with the chat, exactly like the draft (`drop`), and a
	 *  landed send spends it. */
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

	function on_paste(e) {
		const files = [...(e.clipboardData?.files || [])]
		if (!files.length) return
		// A pasted picture is the message; the text it came with is not.
		e.preventDefault()
		on_files(files)
	}

	async function submit() {
		const text = input.trim()
		if (!can_send) return
		// The reference rides **the message this POST carries** (`store/turns.js`
		// puts it on the body as `reply_to`): read before the input clears.
		const answers = pending?.node ?? null
		input = ""
		if (input_el) input_el.style.height = ""
		const sent = await send(text, answers)
		// A send the transport never answered is **not** a failure: it is queued
		// in the log, and the words are already there.
		if (sent && !sent.ok && !sent.queued && !input) input = text
		// The reference landed (or is owed): the chip's work is done. A refusal
		// keeps it — the words come back, and so does what they answer.
		if (sent?.ok || sent?.queued) pending = null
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

	/** Leaving a chat blanks the composer: the draft belongs to the chat it was
	 *  typed in (`App.svelte`'s `drop_draft`), and the reply with it. */
	export function drop() {
		input = ""
		if (input_el) input_el.style.height = ""
		pending = null
		clear_attachments()
	}

	onDestroy(() => {
		clearTimeout(tray_timer)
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
	<FileChips files={$attachments} editable on_remove={unattach} />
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
	<div class="composer-row">
		<button class="attach" title="Attach files" aria-label="Attach files" on:click={() => file_el?.click()}>
			<!-- The clip that means Attach, drawn: the plane's own kin, in the 24-box
			     the house draws every mark in (`ActIcon.svelte`, and the wallpaper
			     that scatters the same ones). The path is the wire in its own frame —
			     a run down, the wrap that makes it a clip, a turn, the inner run — and
			     the transform stands that frame's middle (12, 11.25) on the box's,
			     on the diagonal the plane leans along. -->
			<svg class="attach-mark" viewBox="0 0 24 24" aria-hidden="true">
				<g transform="translate(12 12) rotate(45) scale(1.09) translate(-12 -11.25)">
					<path d="M8.4 4V14.9a3.6 3.6 0 0 0 7.2 0V7.6a1.8 1.8 0 0 0-3.6 0v4.9" />
				</g>
			</svg>
		</button>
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
			disabled={!can_send}
		>
			<!-- The paper plane: the verb, drawn. -->
			<svg class="send-mark" viewBox="0 0 24 24" aria-hidden="true">
				<path d="M2 21l21-9L2 3v7l15 2-15 2v7z" />
			</svg>
		</button>
	</div>

	<input type="file" multiple bind:this={file_el} on:change={pick_files} style="display:none" />
</footer>
