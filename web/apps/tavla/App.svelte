<script>
	import {
		messages, busy, busy_ids, error, send, stop, new_chat, switch_chat, delete_chat,
		conversations, current_id, sidebar_open,
		thinking, thinking_changed, set_thinking,
	} from "./store.js"
	import { autoscroll } from "./lib/autoscroll.js"
	import { autogrow } from "./lib/autogrow.js"
	import { touch } from "./lib/env.js"
	import UserMessage from "./UserMessage.svelte"
	import AssistantMessage from "./AssistantMessage.svelte"

	let input = ""
	let input_el

	const thinking_labels = { off: "Off", high: "High", max: "Max" }

	function submit() {
		const text = input
		input = ""
		if (input_el) input_el.style.height = ""
		send(text)
	}

	function on_keydown(e) {
		if (e.key === "Enter" && !e.shiftKey && !touch) {
			e.preventDefault()
			submit()
		}
	}

	function conv_title(c) {
		return c.title || "New chat"
	}

	function time_ago(ts) {
		if (!ts) return ""
		const min = Math.floor((Date.now() - ts) / 60000)
		if (min < 1) return "now"
		if (min < 60) return `${min}m`
		const hr = Math.floor(min / 60)
		if (hr < 24) return `${hr}h`
		const day = Math.floor(hr / 24)
		if (day < 7) return `${day}d`
		return `${Math.floor(day / 7)}w`
	}

	// Index of the last assistant message — pending dots / reasoning auto-open
	// should track this, not the overall last message (which may be a queued
	// user message appended after the streaming assistant).
	$: last_assistant_idx = (() => {
		for (let i = $messages.length - 1; i >= 0; i--) {
			if ($messages[i].role === "assistant") return i
		}
		return -1
	})()
</script>

<!-- `tavla` is the style scope: index.scss nests everything under it, so
     the sheet can ride along into the shell without touching the chrome. -->
<main class="tavla">
	{#if $sidebar_open}
		<button class="sidebar-backdrop" on:click={() => sidebar_open.set(false)} aria-label="Close sidebar"></button>
		<aside class="sidebar">
			<button class="new-chat-btn" on:click={new_chat}>+ New chat</button>
			<div class="conv-list">
				{#each $conversations as conv (conv.id)}
					<div
						class="conv-item"
						role="button"
						tabindex="0"
						class:active={conv.id === $current_id}
						on:click={() => { switch_chat(conv.id); if (window.innerWidth <= 640) sidebar_open.set(false); }}
						on:keydown={(e) => e.key === "Enter" && switch_chat(conv.id)}
					>
						{#if $busy_ids.has(conv.id)}
							<span class="conv-spinner" />
						{/if}
						<span class="conv-title">{conv_title(conv)}</span>
						{#if conv.updated}
							<span class="conv-time">{time_ago(conv.updated)}</span>
						{/if}
						<button
							class="conv-delete"
							on:click|stopPropagation={() => delete_chat(conv.id)}
							title="Delete"
						>✕</button>
					</div>
				{/each}
			</div>
		</aside>
	{/if}

	<div class="chat-area">
		<header>
			<div class="header-left">
				<button class="ghost icon" on:click={() => sidebar_open.set(!$sidebar_open)} title="Toggle sidebar">☰</button>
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

			{#each $messages as msg, i}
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

		<footer>
			<textarea
				rows="1"
				placeholder="Message…"
				autocapitalize="sentences"
				bind:value={input}
				bind:this={input_el}
				use:autogrow
				on:keydown={on_keydown}
			/>
			{#if $busy}
				<button class="stop-btn" on:click={stop}>Stop</button>
			{/if}
			<button on:click={submit} disabled={!input.trim()}>Send</button>
		</footer>
	</div>
</main>
