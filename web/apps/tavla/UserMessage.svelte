<script>
	import { tick } from "svelte"
	import { busy, edit_user, delete_queued, delete_message } from "./store.js"
	import { autogrow } from "./lib/autogrow.js"
	import { touch } from "./lib/env.js"

	export let msg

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
			<textarea bind:value={edit_text} bind:this={edit_el} use:autogrow on:keydown={on_keydown} />
			<div class="row">
				<button on:click={save_edit} disabled={!edit_text.trim()}>Send</button>
				<button class="ghost" on:click={() => (editing = false)}>Cancel</button>
			</div>
		</div>
	{:else if msg.queued}
		<div class="queued-msg">
			<span class="queued-label">queued</span>
			<span class="queued-text">{msg.content}</span>
			<button class="queued-delete" on:click={() => delete_queued(msg)} title="Cancel">✕</button>
		</div>
	{:else}
		<div class="bubble">{msg.content}</div>
		<div class="actions">
			<button title="Copy" on:click={copy}>{copied ? "✓" : "⧉"}</button>
			<button title="Edit &amp; resend" on:click={start_edit} disabled={$busy}>✎</button>
			<button
				title="Delete from this conversation"
				on:click={() => delete_message(msg)}
				disabled={$busy}
			>✕</button>
		</div>
	{/if}
</article>
