<script>
	import { onMount } from "svelte"
	import Takeover from "@comps/Takeover.svelte"
	import {
		messages, busy, error, send, stop, new_chat, switch_chat, delete_chat, rename_chat,
		conversations, current_id, sidebar_open,
		thinking, thinking_changed, set_thinking,
		attachments, uploading, attach, unattach,
	} from "./store.js"
	import { autoscroll } from "./lib/autoscroll.js"
	import { autogrow } from "./lib/autogrow.js"
	import { touch } from "./lib/env.js"
	import UserMessage from "./UserMessage.svelte"
	import AssistantMessage from "./AssistantMessage.svelte"
	import FileChips from "./FileChips.svelte"

	let input = ""
	let input_el
	let file_el

	// ── Files (lib/attach.js holds them; these are the two ways in) ────
	/** A drag is over the chat — the veil says "let go", and a drag ends with
	 *  a drop, a leave *or* Escape, so it is counted, not a bool. */
	let dragging = 0

	const holds_files = (dt) => [...(dt?.types || [])].includes("Files")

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

	function on_dragenter(e) {
		if (holds_files(e.dataTransfer)) {
			e.preventDefault()
			dragging++
		}
	}

	function on_dragover(e) {
		if (!holds_files(e.dataTransfer)) return
		e.preventDefault()
		e.dataTransfer.dropEffect = "copy"
	}

	function on_dragleave(e) {
		// Out of the window with no element taking the drag: the counter can't
		// be trusted any more, so the veil goes rather than sticking.
		if (!e.relatedTarget) dragging = 0
		else if (dragging > 0) dragging--
	}

	function on_drop(e) {
		if (!holds_files(e.dataTransfer)) return
		e.preventDefault()
		dragging = 0
		on_files(e.dataTransfer.files)
	}

	const thinking_labels = { off: "Off", high: "High", max: "Max" }

	// Narrow, the sidebar is a drawer over the chat — a takeover, so the
	// corner gear steps aside (docs/ui/chrome.md). Wide, it is a column
	// beside it: furniture, which pays the notch like everything else.
	const mq = typeof window !== "undefined" ? window.matchMedia("(max-width: 40rem)") : null
	let narrow = mq?.matches ?? false
	onMount(() => {
		const on = (e) => (narrow = e.matches)
		mq?.addEventListener("change", on)
		return () => mq?.removeEventListener("change", on)
	})

	async function submit() {
		// Trimmed: the box stores it that way (a markdown line). A message may
		// be files and no words — then the files are the message.
		const text = input.trim()
		if ((!text && !$attachments.length) || $busy || $uploading) return
		input = ""
		if (input_el) input_el.style.height = ""
		const sent = await send(text)
		// A failed POST returns the text to the input box (rule 4) — unless
		// something new is already being typed there. The files come back on
		// their own (store.js).
		if (sent && !sent.ok && !input) input = text
	}

	function on_keydown(e) {
		if (e.key === "Enter" && !e.shiftKey && !touch) {
			e.preventDefault()
			submit()
		}
	}

	// ── The drawer ────────────────────────────────────────────────────
	function conv_title(c) {
		return c.title || "New chat"
	}

	/** Newest first, under the day it was last touched. */
	function group_by_day(list) {
		const now = new Date()
		const today = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()
		const day = 86400000
		const since = [
			["Today", today],
			["Yesterday", today - day],
			["This week", today - 6 * day],
			["This month", today - 30 * day],
		]
		const groups = new Map()
		for (const c of list) {
			const t = c.updated || 0
			const label = since.find(([, from]) => t >= from)?.[0] ?? "Earlier"
			if (!groups.has(label)) groups.set(label, [])
			groups.get(label).push(c)
		}
		return [...groups].map(([label, items]) => ({ label, items }))
	}
	$: groups = group_by_day($conversations)

	function open(id) {
		switch_chat(id)
		if (narrow) sidebar_open.set(false)
	}

	function start_new() {
		new_chat()
		if (narrow) sidebar_open.set(false)
	}

	/** The row being renamed, and the name as typed. */
	let renaming = null
	let rename_text = ""
	/** The row asking "delete this?" */
	let confirming = null

	function start_rename(conv) {
		confirming = null
		renaming = conv.id
		rename_text = conv.title || ""
	}

	function finish_rename() {
		const id = renaming
		renaming = null
		if (id) rename_chat(id, rename_text)
	}

	function rename_key(e) {
		e.stopPropagation()
		if (e.key === "Enter") {
			e.preventDefault()
			finish_rename()
		} else if (e.key === "Escape") {
			renaming = null
		}
	}

	function ask_delete(conv) {
		renaming = null
		confirming = conv.id
	}

	function confirm_delete(id) {
		confirming = null
		delete_chat(id)
	}

	const select_all = (el) => {
		el.focus()
		el.select()
	}

	// Index of the last assistant message — the action row should track
	// this, not the overall last message (the log may end with the ghost,
	// the user's just-sent bubble).
	$: last_assistant_idx = (() => {
		for (let i = $messages.length - 1; i >= 0; i--) {
			if ($messages[i].role === "assistant") return i
		}
		return -1
	})()
</script>

<!-- `tavla` is the style scope: index.scss nests everything under it, so
     the sheet can ride along into the shell without touching the chrome. -->
<main
	class="tavla"
	on:dragenter={on_dragenter}
	on:dragover={on_dragover}
	on:dragleave={on_dragleave}
	on:drop={on_drop}
>
	{#if $sidebar_open}
		{#if narrow}
			<Takeover />
			<button class="sidebar-backdrop" on:click={() => sidebar_open.set(false)} aria-label="Close the drawer"></button>
		{/if}
		<!-- The notch classes only when it stands beside the chat: a takeover
		     must not wear them (there is no gear in front of it to dodge). -->
		<aside class="sidebar" class:serration-pad={!narrow} class:drawer={narrow}>
			<div class="sidebar-top" class:notch-clear={!narrow}>
				<button class="new-chat-btn" on:click={start_new}>+ New chat</button>
				{#if narrow}
					<button class="conv-act close" on:click={() => sidebar_open.set(false)} title="Close">✕</button>
				{/if}
			</div>
			<nav class="conv-list">
				{#if !$conversations.length}
					<p class="conv-empty">Nothing yet. Ask something.</p>
				{/if}
				{#each groups as g (g.label)}
					<h3 class="conv-group">{g.label}</h3>
					{#each g.items as conv (conv.id)}
						<div
							class="conv-item"
							role="button"
							tabindex="0"
							class:active={conv.id === $current_id}
							class:confirming={confirming === conv.id}
							on:click={() => open(conv.id)}
							on:keydown={(e) => e.key === "Enter" && open(conv.id)}
						>
							{#if conv.running}
								<span class="conv-spinner" />
							{/if}
							{#if renaming === conv.id}
								<input
									class="conv-rename"
									bind:value={rename_text}
									use:select_all
									maxlength="80"
									placeholder={conv_title(conv)}
									on:keydown={rename_key}
									on:blur={finish_rename}
									on:click|stopPropagation
								/>
							{:else if confirming === conv.id}
								<span class="conv-title">Delete this chat?</span>
								<button class="conv-act yes" on:click|stopPropagation={() => confirm_delete(conv.id)}>Delete</button>
								<button class="conv-act" on:click|stopPropagation={() => (confirming = null)}>Keep</button>
							{:else}
								<span class="conv-title">{conv_title(conv)}</span>
								<span class="conv-acts">
									<button
										class="conv-act"
										title={conv.running ? "Still answering" : "Rename"}
										disabled={conv.running}
										on:click|stopPropagation={() => start_rename(conv)}
									>✎</button>
									<button class="conv-act" title="Delete" on:click|stopPropagation={() => ask_delete(conv)}>✕</button>
								</span>
							{/if}
						</div>
					{/each}
				{/each}
			</nav>
		</aside>
	{/if}

	<div class="chat-area">
		<header class="serration-pad">
			<div class="header-left notch-clear">
				<button class="ghost icon" on:click={() => sidebar_open.set(!$sidebar_open)} title="Chats">☰</button>
				<h1>Tavla</h1>
			</div>
			<div class="header-right">
				<select
					class="thinking-select"
					class:changed={$thinking_changed}
					value={$thinking}
					disabled={$busy}
					on:change={(e) => set_thinking(e.target.value)}
					title={$current_id
						? "Reasoning effort for this conversation, on every device. Changing it mid-chat makes the model re-read the whole conversation."
						: "Reasoning effort new chats start at."}
				>
					<option value="off">Thinking: Off</option>
					<option value="high">Thinking: High</option>
					<option value="max">Thinking: Max</option>
				</select>
			</div>
		</header>

		{#if $thinking_changed}
			<div class="thinking-notice">
				Thinking set to <b>{thinking_labels[$thinking] ?? $thinking}</b> for this chat — the next
				reply re-reads the whole conversation, so the first token will take a while.
			</div>
		{/if}

		<section class="log" use:autoscroll={{ busy: $busy, id: $current_id }}>
			{#if !$messages.length}
				<div class="empty">
					<h2>Ask anything</h2>
					<p>The model can search the web, run commands, generate images &amp; charts, check the weather…</p>
				</div>
			{/if}

			<!-- Keyed by the box's node — pending carries the node its save will
			     have, so the DOM survives the pending→saved swap; the ghost is
			     the one nodeless entry, and there is at most one. -->
			{#each $messages as msg, i (msg.node ?? "ghost")}
				{#if msg.role === "user"}
					<UserMessage {msg} />
				{:else}
					<AssistantMessage {msg} last={i === last_assistant_idx} />
				{/if}
			{/each}

			{#if $error}
				<article class="msg"><div class="bubble error">{$error}</div></article>
			{/if}
		</section>

		{#if dragging > 0}
			<!-- The veil: let go anywhere on the chat and the files are in. -->
			<div class="drop-veil">Drop files to attach them</div>
		{/if}

		<footer>
			<FileChips files={$attachments} editable on_remove={unattach} />
			<div class="composer-row">
				<button class="attach" title="Attach files" aria-label="Attach files" on:click={() => file_el?.click()}>📎</button>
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
				{#if $busy}
					<button class="stop-btn" on:click={stop}>Stop</button>
				{/if}
				<button
					on:click={submit}
					disabled={(!input.trim() && !$attachments.length) || $busy || $uploading}
				>Send</button>
			</div>

			<input type="file" multiple bind:this={file_el} on:change={pick_files} style="display:none" />
		</footer>
	</div>
</main>
