<script>
	import { onDestroy, onMount } from "svelte"
	import Takeover from "@comps/Takeover.svelte"
	import PassedSince from "@comps/PassedSince.svelte"
	import {
		messages, busy, error, send, stop, new_chat, switch_chat, delete_chat, rename_chat,
		conversations, current_id, sidebar_open, transcript, user_settings,
		thinking, thinking_changed, set_thinking,
		attachments, uploading, attach, unattach,
		search_chats, copy_export,
	} from "./store.js"
	import { autoscroll } from "./lib/autoscroll.js"
	import { autogrow } from "./lib/autogrow.js"
	import { touch } from "./lib/env.js"
	import { clean, latest, step, split } from "./lib/search.js"
	import { href as export_href, file_name } from "./lib/export_md.js"
	import { absolute, iso } from "./lib/time.js"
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

	/** What the box answers as, for the empty state (`models.big_name`,
	 *  `assistant.name` behind it). Until the view lands it is the model. */
	$: model = $user_settings?.model || "the model"

	// ── Search (docs/tavla.md §3) ───────────────────────────────────────
	// The input sits at the top of the drawer and its answers *replace* the
	// list while there is a query in it: one list, one place to look, nothing
	// to close afterwards. The finding is the box's (`search` on the socket);
	// this side owns the query, the ticket, and where the cursor stands
	// (lib/search.js, tested bare).
	const SEARCH_DEBOUNCE = 120

	let query = ""
	/** The rows the box answered with, and the query they answer. */
	let hits = []
	let asked = ""
	let search_failed = false
	/** Which row Enter opens: the top hit until the arrows move. */
	let cursor = 0
	const tickets = latest()
	let search_timer = null

	/** A query in the box means results: the list is the answers now. */
	$: searching = clean(query) !== ""
	/** The answer on screen is the answer to *this* query — so an empty list
	 *  is "nothing matches" and not "not back yet". */
	$: answered = searching && asked === clean(query)

	function on_search_input(e) {
		// The box's own text, whatever order Svelte runs the binding and this
		// handler in; assigning it here keeps both halves honest.
		query = e?.currentTarget?.value ?? query
		clearTimeout(search_timer)
		// A ticket per keystroke: an answer for a query already typed past is
		// nobody's business when it lands.
		const ticket = tickets.take()
		const q = clean(query)
		if (!q) {
			clear_search()
			return
		}
		search_timer = setTimeout(() => ask(q, ticket), SEARCH_DEBOUNCE)
	}

	async function ask(q, ticket) {
		const answer = await search_chats(q)
		if (!tickets.current(ticket)) return
		hits = answer.hits
		asked = q
		search_failed = !answer.ok
		cursor = 0
	}

	/** Leave the search state: the empty input, the list as it was. */
	function clear_search() {
		clearTimeout(search_timer)
		tickets.take()
		query = ""
		hits = []
		asked = ""
		search_failed = false
		cursor = 0
	}

	function search_key(e) {
		if (e.key === "Escape") {
			e.preventDefault()
			clear_search()
			return
		}
		if (!searching || !hits.length) return
		if (e.key === "ArrowDown" || e.key === "ArrowUp") {
			e.preventDefault()
			cursor = step(cursor, hits.length, e.key === "ArrowDown" ? 1 : -1)
		} else if (e.key === "Enter") {
			// Enter opens the top hit, or the one the arrows are standing on.
			e.preventDefault()
			open((hits[cursor] ?? hits[0]).id)
		}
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
		clear_search()
		switch_chat(id)
		if (narrow) sidebar_open.set(false)
	}

	function start_new() {
		clear_search()
		new_chat()
		if (narrow) sidebar_open.set(false)
	}

	// ── The header: the room's name, and the ⋯ ────────────────────────
	/** The header titles the room (`docs/tavla.md` §9, P4): the name a person
	 *  gave it, else the first thing asked in it. */
	$: room = $transcript?.title || "New chat"

	/** A chat exists once its first send saves — before that there is no
	 *  transcript to leave. */
	$: exportable = !!$current_id && ($transcript?.seq ?? 0) > 0

	let menu_open = false
	/** The copy item's quiet confirmation: "" | "copied" | "failed". */
	let copy_state = ""
	let copy_timer = null
	let menu_el

	function close_menu() {
		menu_open = false
	}

	/** A click anywhere else puts the menu away. */
	function on_window_click(e) {
		if (menu_open && menu_el && !menu_el.contains(e.target)) close_menu()
	}

	/** …and so does Escape, from wherever the focus is. */
	function on_window_keydown(e) {
		if (menu_open && e.key === "Escape") close_menu()
	}

	async function copy_md() {
		clearTimeout(copy_timer)
		copy_state = (await copy_export($current_id)) ? "copied" : "failed"
		copy_timer = setTimeout(() => (copy_state = ""), 1600)
	}

	onDestroy(() => {
		clearTimeout(search_timer)
		clearTimeout(copy_timer)
	})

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

<!-- A click anywhere but the menu puts it away, and so does Escape, wherever
     focus is. Svelte wants this at the top level, so it stands before the app
     rather than inside it. -->
<svelte:window on:click={on_window_click} on:keydown={on_window_keydown} />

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
				<!-- Search first, the new chat under it: the input is the one
				     thing a hand reaches for without looking, and it stays put
				     while its answers replace the list below. -->
				<input
					class="conv-search"
					type="search"
					placeholder="Search chats"
					aria-label="Search chats"
					enterkeyhint="search"
					autocomplete="off"
					bind:value={query}
					on:input={on_search_input}
					on:keydown={search_key}
				/>
				<div class="sidebar-new">
					<button class="new-chat-btn" on:click={start_new}>+ New chat</button>
					{#if narrow}
						<button class="conv-act close" on:click={() => sidebar_open.set(false)} title="Close">✕</button>
					{/if}
				</div>
			</div>
			<nav class="conv-list">
				{#if searching}
					{#each hits as hit, i (hit.id)}
						{@const t = split(hit.title, asked)}
						{@const s = split(hit.snippet, asked)}
						<div
							class="conv-item"
							class:active={hit.id === $current_id}
							class:cursor={i === cursor}
							role="button"
							tabindex="0"
							title={hit.title}
							on:click={() => open(hit.id)}
							on:keydown={(e) => e.key === "Enter" && open(hit.id)}
						>
							<span class="conv-text">
								<span class="conv-title">{t.before}{#if t.hit}<b>{t.hit}</b>{/if}{t.after}</span>
								{#if hit.snippet}<span class="conv-snippet">{s.before}{#if s.hit}<b>{s.hit}</b>{/if}{s.after}</span>{/if}
							</span>
							{#if hit.at}
								<time class="conv-at" datetime={iso(hit.at)} title={absolute(hit.at)}>
									<PassedSince epoch_seconds={hit.at} /> ago
								</time>
							{/if}
						</div>
					{:else}
						<!-- Nothing while the answer is still coming: an empty
						     list is not the same sentence as "nothing matches". -->
						{#if answered && !search_failed}
							<p class="conv-empty">Nothing matches.</p>
						{/if}
					{/each}
					{#if answered && search_failed}
						<p class="conv-empty">Couldn't search just now.</p>
					{/if}
				{:else}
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
				{/if}
			</nav>
		</aside>
	{/if}

	<div class="chat-area">
		<header class="serration-pad">
			<div class="header-left notch-clear">
				<button class="ghost icon" on:click={() => sidebar_open.set(!$sidebar_open)} title="Chats">☰</button>
				<h1 title={room}>{room}</h1>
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
				{#if exportable}
					<!-- The transcript leaving the page: the file itself, and the
					     same bytes on the clipboard. Quiet until the header is
					     hovered — and standing there on a touch screen, which has no
					     hover to reveal it with. -->
					<div class="conv-menu" bind:this={menu_el}>
						<button
							class="ghost icon menu-btn"
							title="This chat"
							aria-haspopup="menu"
							aria-expanded={menu_open}
							on:click={() => (menu_open = !menu_open)}
						>⋯</button>
						{#if menu_open}
							<div class="menu" role="menu">
								<a
									class="menu-item"
									role="menuitem"
									href={export_href($current_id)}
									download={file_name(room)}
									on:click={close_menu}
								>Download .md</a>
								<button class="menu-item" role="menuitem" on:click={copy_md}>
									Copy .md{#if copy_state === "copied"}<span class="tick"> ✓</span>{/if}
								</button>
								{#if copy_state === "failed"}
									<p class="menu-note">Couldn't copy, select it by hand.</p>
								{/if}
							</div>
						{/if}
					</div>
				{/if}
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
					<!-- The model is named, not described: what the household calls
					     it (`models.big_name`, `assistant.name` behind it — the box
					     answers both in the `user` view, `docs/tavla.md` §0). -->
					<h2>Ask {model} anything</h2>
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

<!-- The drawer's search and the header's ⋯: scoped here, so the rules load with
     the island and touch nothing else in the shell. Everything else in the app
     is `index.scss`'s, under `main.tavla`. -->
<style>
	/* ── The header titles the room ──────────────────────────────────── */
	main.tavla .chat-area header .header-left {
		flex: 1;
		min-width: 0;
	}

	/* A long name is one line that ends in an ellipsis, not a header that
	   grows or wraps (the whole name is the h1's own `title`). */
	main.tavla .chat-area header h1 {
		min-width: 0;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	/* ── Search: the input on top, the new chat under it ─────────────── */
	main.tavla .sidebar .sidebar-top {
		flex-direction: column;
		align-items: stretch;
		gap: 0.3rem;
	}

	main.tavla .sidebar .sidebar-new {
		display: flex;
		align-items: center;
		gap: 0.3rem;
	}

	main.tavla .sidebar .conv-search {
		width: 100%;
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

	main.tavla .sidebar .conv-search:focus {
		border-color: #d0a34c;
	}

	/* A result row is a title over an excerpt, with the time beside them. */
	main.tavla .sidebar .conv-text {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 0.05rem;
	}

	main.tavla .sidebar .conv-text .conv-title {
		flex: 0 0 auto;
	}

	main.tavla .sidebar .conv-snippet {
		font-size: 0.75rem;
		opacity: 0.6;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	main.tavla .sidebar .conv-at {
		flex-shrink: 0;
		align-self: flex-start;
		font-size: 0.7rem;
		opacity: 0.5;
	}

	/* The match, wherever it is in the row. */
	main.tavla .sidebar .conv-item b {
		font-weight: 600;
		color: #d0a34c;
	}

	/* Where the arrows stand; the top hit until they move. */
	main.tavla .sidebar .conv-item.cursor {
		opacity: 1;
		background: var(--background-body, #202b38);
	}

	/* ── The header's ⋯ and its menu ─────────────────────────────────── */
	main.tavla .chat-area header .conv-menu {
		position: relative;
		display: flex;
	}

	/* Quiet until the header is hovered or something in it has focus — a touch
	   screen has no hover, so it stands there instead. */
	main.tavla .chat-area header .menu-btn {
		opacity: 0;
		transition: opacity 0.15s ease;
	}

	main.tavla .chat-area header:hover .menu-btn,
	main.tavla .chat-area header:focus-within .menu-btn,
	main.tavla .chat-area header .menu-btn[aria-expanded="true"] {
		opacity: 0.8;
	}

	@media (hover: none) {
		main.tavla .chat-area header .menu-btn {
			opacity: 0.8;
		}
	}

	main.tavla .chat-area header .menu {
		position: absolute;
		top: calc(100% + 0.3rem);
		right: 0;
		z-index: 50;
		display: flex;
		flex-direction: column;
		min-width: 9.5rem;
		padding: 0.25rem;
		background: var(--background-alt, #1a242f);
		border: 1px solid var(--border, #526980);
		border-radius: 0.4rem;
		box-shadow: 0 0.4rem 1rem rgba(0, 0, 0, 0.35);
	}

	main.tavla .chat-area header .menu-item {
		display: block;
		width: 100%;
		box-sizing: border-box;
		margin: 0;
		padding: 0.4rem 0.6rem;
		font: inherit;
		font-size: 0.85rem;
		text-align: left;
		color: inherit;
		text-decoration: none;
		background: none;
		border: none;
		border-radius: 0.25rem;
		cursor: pointer;
		opacity: 0.85;
	}

	main.tavla .chat-area header .menu-item:hover {
		opacity: 1;
		background: var(--background-body, #202b38);
	}

	main.tavla .chat-area header .tick {
		color: #d0a34c;
	}

	main.tavla .chat-area header .menu-note {
		max-width: 13rem;
		margin: 0.2rem 0.4rem 0.3rem;
		font-size: 0.72rem;
		opacity: 0.6;
	}
</style>
