<script>
	import { tick } from "svelte"
	import PassedSince from "@comps/PassedSince.svelte"
	import UserImg from "@comps/UserImg.svelte"
	import { busy, edit_user, delete_message, in_room, people$ } from "./store.js"
	import { autogrow } from "./lib/autogrow.js"
	import { face_of } from "./lib/rooms.js"
	import { touch } from "./lib/env.js"
	import { absolute, iso } from "./lib/time.js"
	import FileChips from "./FileChips.svelte"

	export let msg

	/** The speaker's face: their photo where auth holds one, the mark their name
	 *  draws where it does not (`UserImg`), off the roster every island loads
	 *  once (`store.js`). */
	$: face = face_of(msg.author, $people$.list)

	let copied = false
	let editing = false
	let edit_text = ""
	let edit_el

	async function copy() {
		try {
			await navigator.clipboard.writeText(msg.content)
			copied = true
			setTimeout(() => (copied = false), 1200)
		} catch {}
	}

	async function start_edit() {
		editing = true
		edit_text = msg.content
		await tick()
		edit_el?.focus()
	}

	function save_edit() {
		const text = edit_text
		editing = false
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

<article class="msg user">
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
	{:else if msg.ghost}
		<!-- The ghost: said here, not yet the box's word. It dies the moment the
		     save's view arrives (store.js, rule 4) — or, for one the transport
		     never carried, when the queue drains it (`docs/tavla.md` §9, P8).
		     Queued is quiet: the words are the person's, and a mark says where
		     they stand — never an error bubble. -->
		<FileChips files={msg.attachments} />
		{#if msg.content}
			<div class="bubble" class:sending={!msg.queued && !msg.failed} class:waiting={msg.queued} class:failed={msg.failed}>
				{msg.content}
			</div>
		{/if}
		{#if msg.queued}<span class="state">Waiting to send.</span>{/if}
		{#if msg.failed}<span class="state">Didn't send.</span>{/if}
	{:else}
		<!-- **Who said it** (`docs/tavla.md` §0): in a room, a line of text
		     with no speaker is a wall of unattributed words. The box's own words
		     need no face — its voice is its own — so this is a person's line
		     only, and in the assistant's own chat nobody needs telling. -->
		{#if $in_room && (msg.name || msg.author)}
			<span class="who">
				{#if msg.author}<UserImg size={16} user={msg.author} photo={face.photo} />{/if}
				<span>{msg.name || msg.author}</span>
			</span>
		{/if}
		<!-- A message can be files and no words: then it is the files. -->
		<FileChips files={msg.attachments} />
		{#if msg.content}
			<div class="bubble">{msg.content}</div>
		{/if}
		<div class="actions">
			<button title="Copy" on:click={copy}>{copied ? "✓" : "⧉"}</button>
			<!-- ✎ and ↻ are the assistant's-chat's (`docs/tavla.md` §2): forking a
			     room for everyone is a shared history rewrite, not a message. The
			     ✕ stays — a person may take their own message out. -->
			{#if !$in_room}
				<button title="Edit &amp; resend" on:click={start_edit} disabled={$busy}>✎</button>
			{/if}
			<button
				title="Delete from this conversation"
				on:click={() => delete_message(msg)}
				disabled={$busy}
			>✕</button>
		</div>
	{/if}

	<!-- When it was said (`at`), on hover: the box's own stamp for the node
	     the view keyed this message by (`docs/tavla.md` §9, P4). -->
	{#if msg.at}
		<time class="at" datetime={iso(msg.at)} title={absolute(msg.at)}>
			<PassedSince epoch_seconds={msg.at} /> ago
		</time>
	{/if}
</article>

<style>
	/* The speaker's name, above their own words — a room's messages are
	   several people's, and a name is what tells them apart. */
	.who {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		align-self: flex-end;
		font-size: 0.72rem;
		opacity: 0.55;
	}

	/* The stamp is quiet: always in the DOM — so nothing jumps when it fades in
	   — and it arrives with the hover that already brings the action row. */
	.at {
		align-self: flex-end;
		opacity: 0;
		transition: opacity 0.15s ease;
		font-size: 0.72rem;
		white-space: nowrap;
	}

	/* Where a queued or refused message stands, said once and quietly: one line
	   under the words, never a toast (`docs/tavla.md` §9, P8). */
	.state {
		align-self: flex-end;
		font-size: 0.72rem;
		opacity: 0.55;
	}

	article:hover .at,
	article:focus-within .at {
		opacity: 0.5;
	}

	@media (hover: none) {
		.at {
			opacity: 0.5;
		}
	}
</style>
