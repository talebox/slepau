<!--
	The inspector: the lightbox's panel — a black column beside the stage
	past 900px, a translucent sheet that rides up over the picture on a
	phone. What it says, in a person's order:

	  your words, the librarian's under them, a word to add one;
	  when, and where the bytes sit;
	  the three ways out;
	  everything else behind More, in the same labelled column, the
	  workbench (id, hash, builds, transform) whispering at its tail.

	Nothing here asks for anything by default: every field is a word you
	tap first. Text that may be any length is a Clamped, never a wall.
	Details mounts this fresh for every item (`{#key}`), so nothing has to
	remember to reset; `media` is the held view while a walk's next one is
	in flight, and `ready` says whether it is ours yet.
-->
<script>
	import { createEventDispatcher } from "svelte"
	import { debounce } from "@utils/timeout"
	import { bytes_to_pretty } from "@utils/utils"
	import { share_origin } from "@utils/origin"
	import { fetchE, fetchJson } from "@utils/network"
	import { app_href } from "@stores/registry"
	import { user_claims } from "@stores/user"
	import notifications from "@stores/notifications"
	import Clamped from "./Clamped.svelte"
	import { actions, make_query } from "./store"
	import { at } from "./base"
	import { used_by_shape, spot_path, spot_label } from "./refs"
	import { facts_of, builds_of } from "./facts"
	import {
		taken_label,
		taken_note,
		day_of,
		ts_of_when,
		by_label,
		reads_label,
		heard_excerpt,
		heard_rows,
		HEARD_EXCERPT,
	} from "./librarian"
	import { when_of, when_in, without, WHEN_HINT } from "./filing"

	/** The item on show — the previous one until `id` answers */
	export let media
	/** The item this inspector is for */
	export let id
	/** The transform the stage shows (and Copy link carries) — bound up */
	export let query = ""
	/** …and whether one is typed but not applied yet */
	export let pending = false

	const dispatch = createEventDispatcher()
	const close = () => dispatch("close")
	$: ready = media?.id === id
	const me = user_claims.user
	/** A field you opened takes the caret */
	const focus = (el) => el.focus()
	/** Escape leaves a field, and only the field — the lightbox stays */
	const esc = (leave) => (e) => {
		if (e.key !== "Escape") return
		e.stopPropagation()
		leave()
	}

	// The librarian's word on this item (`GET /lanli/about`): asked once
	// the view is in, and again on every `media/{id}` ping, so a told fact
	// or a fresh look lands without a reload. A 404, or no lanli on this
	// box, just leaves its lines out — an inspector line is never worth an
	// error box.
	let librarian
	let asked_b3
	$: if (ready) load_librarian(media.meta?.b3)
	async function load_librarian(b3) {
		asked_b3 = b3
		if (!b3) return (librarian = undefined)
		try {
			const v = await fetchE("/lanli/about", { query: { b3 } }).then((r) => r.json())
			if (asked_b3 === b3) librarian = v
		} catch {
			if (asked_b3 === b3) librarian = undefined
		}
	}
	// Its answer, only while it is about these bytes
	$: look = librarian?.b3 === media?.meta?.b3 ? librarian : undefined
	$: told = look?.told ?? []
	// What it is, in a line: the look's caption, else what the file says
	// of itself (a track's title, artist, album)
	$: caption = look?.caption || look?.tagged || ""
	$: reads = reads_label(look?.seen_text)
	$: tags = look?.tags ?? []
	/** Tags past this many wait behind a "+N" */
	const TAGS = 8
	let all_tags = false

	// The record's conscience — who uses it ("Used by"), where its bytes
	// came from ("From"). Two quiet reads; a failure renders nothing.
	let spots = []
	let used_by // {named: [{id, title}], more} — once the titles are in
	actions.media
		.spots_of(id)
		.then((v) => (spots = v.spots ?? []))
		.catch(() => {})
	actions.media
		.refs_of(id)
		.then(async (refs) => {
			const shape = used_by_shape(refs)
			const named = await Promise.all(
				shape.named.map((cid) => actions.media.note_title(cid).then((title) => ({ id: cid, title })))
			)
			used_by = { named, more: shape.more }
		})
		.catch(() => {})
	$: used_tail = !used_by?.more
		? ""
		: used_by.named.length
			? ` …and ${used_by.more} more`
			: `${used_by.more} ${used_by.more === 1 ? "place" : "places"}`

	// Telling the librarian in your words (`POST /lanli/told`), behind a
	// word — the field opens when you mean it. A when in the words? The
	// page reads it, the librarian only when the page can't; the note kept
	// is the what — the sentence without its time words — and the date is
	// an offer, one tap away. A word comes back with `DELETE
	// /lanli/told/{id}` — your own only; the server says so if not.
	let tell_open = false
	let tell_text = ""
	let telling = false
	let offer = null
	function close_tell() {
		tell_open = false
		tell_text = ""
	}
	async function tell() {
		const text = tell_text.trim()
		const b3 = ready && media.meta?.b3
		if (!text || telling || !b3) return
		telling = true
		try {
			const found = when_in(text)
			let date = found?.date ?? null
			let note = found ? without(text, found.words) : text
			if (!found) {
				const r = await fetchJson("/lanli/when", { body: { text } })
					.then((v) => v.json())
					.catch(() => null)
				date = r?.date ?? null
				if (r?.note) note = r.note
			}
			await fetchJson("/lanli/told", { body: { b3s: [b3], text: note } })
			close_tell()
			offer = date
			await load_librarian(b3)
		} catch (e) {
			notifications.addError(`Couldn't tell the librarian: ${e}`)
		}
		telling = false
	}
	function untell(told_id) {
		fetchJson(`/lanli/told/${told_id}`, { method: "DELETE" })
			.then(() => load_librarian(media.meta?.b3))
			.catch((e) => notifications.addError(`Couldn't take that back: ${e}`))
	}

	// The date: the one fact you may overrule. Noon UTC of the day you
	// pick, so the day survives every timezone (`librarian.js`).
	let date_editing = false
	let date_text = ""
	$: parsed = when_of(date_text)
	$: note = taken_note(media?.taken, look?.when_guess)
	function edit_date() {
		date_text = media.taken?.ts ? day_of(media.taken.ts) : ""
		date_editing = true
	}
	const leave_date = () => (date_editing = false)
	function patch_taken(taken) {
		// The reply's own `media/{id}` ping refreshes the row
		fetchJson(`/media/media/${media.id}`, { method: "PATCH", body: { taken } })
			.then(leave_date)
			.catch((e) => notifications.addError(`Couldn't save the date: ${e}`))
	}
	function save_date() {
		const ts = ts_of_when(parsed)
		if (ts === undefined) return notifications.addError("Say when — a year is enough.")
		patch_taken({ ts })
	}
	function take_offer() {
		const ts = ts_of_when(offer)
		offer = null
		if (ts !== undefined) patch_taken({ ts })
	}

	// Sharing. On is the one promote-and-publish statement (tier is a cost
	// tier, underwater by doctrine — docs/anchor.md — so the wall, no share
	// bit on a kept record, is walked around through the front door). Off
	// is just the bit: unsharing never demotes anything anywhere.
	const share = (on) =>
		actions.media.patch(
			on ? { id: media.id, tier: "curated", shared: true } : { id: media.id, shared: false }
		)
	function copy_link() {
		// Copying a link IS meaning to share it — a checkbox would only ask
		// what the copy already said, so it flips on quietly. Absolute, from
		// `share_origin`: in the app the page's origin is the webview's,
		// which nobody else can open.
		if (!media.shared) share(true)
		const href = new URL(`/media/media/${media.id}${make_query(query)}`, share_origin()).href
		navigator.clipboard.writeText(href).then(
			() => notifications.add("Link copied — anyone with it can view."),
			() => notifications.addError("Couldn't copy, select it by hand.")
		)
	}

	// The transform: one input that changes what the stage shows — and
	// what Copy link carries. Behind a word like every field; applied on
	// Enter, on blur, or 600ms after the last keystroke.
	let transform_open = false
	let typed = ""
	function apply() {
		query = typed
		pending = false
	}
	function on_typed() {
		pending = true
		debounce(apply, 600, "query")
	}
	function leave_transform() {
		typed = ""
		apply()
		transform_open = false
	}

	$: facts = facts_of(media, bytes_to_pretty)
	$: builds = builds_of(media)
	let more = false
	let heard_open = false
</script>

<aside class="inspector">
	{#if told.length || caption}
		<div class="story">
			{#each told as t (t.id)}
				<div class="word">
					<Clamped text="“{t.text}”" tail="— {by_label(t.by, me)}">
						{#if t.by === me}
							<button class="quiet" title="Take it back" on:click={() => untell(t.id)}>✕</button>
						{/if}
					</Clamped>
				</div>
			{/each}
			{#if caption}
				<div class="caption" class:second={told.length > 0}>
					<Clamped text={caption} />
				</div>
			{/if}
		</div>
	{/if}
	{#if look}
		{#if tell_open}
			<form class="field" on:submit|preventDefault={tell}>
				<input
					placeholder="What, who, when…"
					maxlength="2000"
					bind:value={tell_text}
					use:focus
					on:keydown={esc(close_tell)}
				/>
				<button type="submit" disabled={!tell_text.trim() || telling}>Send</button>
				<button type="button" class="quiet" title="Never mind" on:click={close_tell}>✕</button>
			</form>
		{:else}
			<div class="acts">
				<button class="quiet act" on:click={() => (tell_open = true)}>Add a word</button>
				{#if offer}
					<button class="quiet act" on:click={take_offer}>Date it {offer}?</button>
				{/if}
			</div>
		{/if}
	{/if}

	<dl class="lines">
		<dt>When</dt>
		<dd>
			{#if date_editing}
				<form class="field" on:submit|preventDefault={save_date}>
					<input
						placeholder={WHEN_HINT}
						bind:value={date_text}
						use:focus
						on:keydown={esc(leave_date)}
					/>
					<button type="submit">Save</button>
				</form>
				<small class="hint">
					{#if !date_text.trim()}A year will do.{:else if parsed}Parsed: {parsed}{:else}Not a date I
						can read yet.{/if}
				</small>
				<span class="row">
					{#if media.taken}
						<button
							class="quiet act"
							title="Back to what the camera or the name says"
							on:click={() => patch_taken(null)}>Clear</button
						>
					{/if}
					<button class="quiet" on:click={leave_date}>Cancel</button>
				</span>
			{:else}
				{taken_label(media.taken)}
				<button class="quiet act" title="Set it by hand" on:click={edit_date}
					>{media.taken ? "Edit" : "Set one"}</button
				>
				{#if note}<small class="hint">{note}</small>{/if}
			{/if}
		</dd>
		{#if spots.length}
			<dt>From</dt>
			<dd>
				<a href={at(spot_path(spots[0]))} on:click={close}>{spot_label(spots[0])}</a>
				{#if spots.length > 1}<small class="muted">+{spots.length - 1}</small>{/if}
			</dd>
		{/if}
	</dl>

	<!-- Three of the same button: the state you can flip, and the two ways out -->
	<div class="bar">
		<button
			class:on={media.shared}
			title={media.shared
				? "Anyone with the link can view — click to make it yours alone"
				: "Yours alone — copying the link shares it; click to share now"}
			on:click={() => share(!media.shared)}
		>
			<span class="dot" />{media.shared ? "Link is live" : "Private"}
		</button>
		<button
			title="Copy a link to this view{query ? ', transform included' : ''} — copying also turns sharing on"
			on:click={copy_link}>Copy link</button
		>
		<a
			href="/media/media/{media.id}?raw=true"
			download={media.name || media.id}
			title="The original file, exactly as uploaded">Download</a
		>
	</div>

	<!-- The fold: one word on a row of its own height, so nothing moves
	     when it flips -->
	<div class="fold">
		<button class="quiet" on:click={() => (more = !more)}>{more ? "Less ▴" : "More ▾"}</button>
	</div>

	{#if more}
		<dl class="lines">
			{#if tags.length}
				<dt>Tags</dt>
				<dd class="tags">
					{#each all_tags ? tags : tags.slice(0, TAGS) as tag (tag)}<span class="tag">{tag}</span>{/each}
					{#if tags.length > TAGS}
						<button class="quiet act" on:click={() => (all_tags = !all_tags)}
							>{all_tags ? "less" : `+${tags.length - TAGS}`}</button
						>
					{/if}
				</dd>
			{/if}
			{#if look?.tagged && look?.caption}
				<dt>Tagged</dt>
				<dd><Clamped text={look.tagged} /></dd>
			{/if}
			{#if reads}
				<dt>Read as</dt>
				<dd><Clamped text={reads} lines={4} /></dd>
			{/if}
			{#if look?.heard}
				<!-- The first minute's words: an excerpt, and all of it on request -->
				<dt>Heard as</dt>
				<dd class="heard">
					{#if heard_open}
						<textarea readonly rows={heard_rows(look.heard)}>{look.heard}</textarea>
					{:else}
						<i>“{heard_excerpt(look.heard)}”</i>
					{/if}
					{#if look.heard.length > HEARD_EXCERPT}
						<button class="quiet act" on:click={() => (heard_open = !heard_open)}
							>{heard_open ? "less" : "all of it"}</button
						>
					{/if}
				</dd>
			{/if}
			{#if used_by?.named.length || used_by?.more}
				<dt>Used by</dt>
				<dd>
					{#each used_by.named as n, i (n.id)}{i ? ", " : ""}{#if n.title}<a
								href={app_href("chunk", `/app/edit/${n.id}`)}>“{n.title}”</a
							>{:else}a note you can't see{/if}{/each}{used_tail}
				</dd>
			{/if}
			{#if spots.length > 1}
				<dt>Also at</dt>
				<dd>
					{#each spots.slice(1) as sp (sp.entry)}
						<div><a href={at(spot_path(sp))} on:click={close}>{spot_label(sp)}</a></div>
					{/each}
				</dd>
			{/if}
			{#each facts as [fact, value] (fact)}
				<dt>{fact}</dt>
				<dd>{value}</dd>
			{/each}
		</dl>

		<!-- The workbench: dev-facing, so it whispers -->
		<dl class="lines dev">
			<dt>Id</dt>
			<dd><code>{media.id}</code></dd>
			<dt>Hash</dt>
			<dd><code>{media.meta.hash}</code></dd>
			<dt>Builds</dt>
			<dd>
				<details>
					<summary
						><span class="dot" class:bad={builds.failed} />{builds.list.length} built · {builds.hits}
						hits</summary
					>
					{#each builds.list as v (v.key)}
						<div class="build">
							<code>{v.key}</code>
							{v.meta.type}
							{#if v.error}
								<b class="failed" title={v.error}>Failed ⚠️</b>
							{:else}
								<b>{v.time.toFixed(1)}s {bytes_to_pretty(v.meta.size)}</b>
								<small>{v.count} hits</small>
							{/if}
						</div>
					{:else}
						<div>No conversions yet.</div>
					{/each}
					{#if !media.meta?.probe}
						<small class="hint"
							>Not probed yet — legacy uploads are swept in the background, and anything
							served from here heals at its first conversion.</small
						>
					{/if}
				</details>
			</dd>
			<dt>Transform</dt>
			<dd>
				{#if transform_open || query}
					<form class="field" on:submit|preventDefault={apply}>
						<input
							bind:value={typed}
							on:input={on_typed}
							on:blur={apply}
							placeholder="max=800x&type=auto"
							use:focus
							on:keydown={esc(leave_transform)}
						/>
					</form>
					<small class="hint">
						Changes the stage — and what Copy link carries. Try <code>max=800x</code>,
						<code>crop=800x600+10+20</code>, <code>ss=50%</code>, <code>cut=10-20</code>,
						<code>page=2</code>.
					</small>
				{:else}
					<button class="quiet act" on:click={() => (transform_open = true)}>Set one</button>
				{/if}
			</dd>
		</dl>
	{/if}
</aside>

<style>
	.inspector {
		position: relative;
		min-width: 0;
		overflow-x: hidden;
		overflow-wrap: anywhere;
		font-size: 0.9em;
		line-height: 1.4;
		color: var(--text-main);
	}
	/* Beside the stage: a black column that scrolls on its own, its first
	   lines under the bar's blur */
	@media (min-width: 900px) {
		.inspector {
			min-height: 0;
			overflow-y: auto;
			padding: calc(var(--bar-h, 52px) + 10px) 18px 28px 20px;
			background: #000;
		}
	}
	/* Under it: a sheet — translucent, rounded, riding up over the picture
	   from wherever the scroll starts (Details makes the stage sticky). A
	   grab bar says so. */
	@media (max-width: 899px) {
		.inspector {
			min-height: var(--peek, 128px);
			padding: 22px 16px 72px;
			border-radius: 18px 18px 0 0;
			background: rgba(0, 0, 0, 0.62);
			-webkit-backdrop-filter: blur(24px) saturate(1.2);
			backdrop-filter: blur(24px) saturate(1.2);
		}
		.inspector::before {
			content: "";
			position: absolute;
			top: 8px;
			left: 50%;
			width: 36px;
			height: 4px;
			transform: translateX(-50%);
			border-radius: 2px;
			background: #ffffff33;
		}
	}
	.muted {
		color: var(--text-muted);
	}

	/* Your words lead, at full size; the librarian's caption follows,
	   muted. With no word of yours the caption is the lead and keeps its
	   colour. Both are Clamped, so the longest of them is three lines. */
	.story {
		margin: 0 0 0.3em;
	}
	.word,
	.caption {
		margin-block: 0.25em;
		font-size: 1.1em;
		line-height: 1.35;
	}
	.caption.second {
		font-size: 1em;
		color: var(--text-muted);
	}
	.acts {
		display: flex;
		flex-wrap: wrap;
		gap: 0 1em;
		margin: 0.1em 0 0.2em;
	}

	/* A field is an input and its one button on a line, and nothing else
	   shares it. On black, glass. */
	.field {
		display: flex;
		align-items: center;
		gap: 6px;
		margin: 0.4em 0 0.3em;
	}
	.field input {
		flex: 1;
		min-width: 0;
		margin: 0;
		padding: 7px 10px;
		color: var(--form-text);
		background: #ffffff14;
		border: 1px solid #ffffff1a;
		border-radius: 8px;
	}
	.field input:focus {
		border-color: var(--focus);
	}
	.field button[type="submit"] {
		margin: 0;
		padding: 7px 12px;
		color: var(--text-main);
		background: #ffffff14;
		border: 1px solid #ffffff1f;
		border-radius: 8px;
	}
	.field button:disabled {
		opacity: 0.5;
	}
	.hint {
		display: block;
		margin: 0.15em 0;
		color: var(--text-muted);
	}

	/* A quiet button is a word: no box, muted, brighter under the pointer.
	   With .act it is a word that does something — the link colour. */
	.quiet {
		margin: 0;
		padding: 0 0.15em;
		font-size: inherit;
		background: none;
		border: none;
		color: var(--text-muted);
		cursor: pointer;
	}
	.quiet:hover {
		color: var(--text-main);
	}
	.act,
	.act:hover {
		color: var(--links);
	}
	.act:hover {
		text-decoration: underline;
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 10px;
	}

	/* The column: a label in the quiet register, the fact beside it. The
	   width is in rem so the top list and the ones behind More share one
	   gutter. */
	.lines {
		display: grid;
		grid-template-columns: 4rem minmax(0, 1fr);
		gap: 0.5em 0.6em;
		align-items: baseline;
		margin: 0.8em 0;
	}
	.lines dt {
		margin: 0;
		color: var(--text-muted);
		font-size: 0.72em;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.lines dd {
		margin: 0;
		min-width: 0;
	}
	.lines .field {
		margin-top: 0;
	}

	/* One row, three of the same glass button; the state chip goes
	   --tone-ok when eyes are on it, the same green the whole selection
	   story uses. */
	.bar {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 6px;
		margin: 0.9em 0 0.2em;
	}
	.bar button,
	.bar a {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: 6px;
		margin: 0;
		padding: 7px 8px;
		font-size: inherit;
		color: var(--text-main);
		background: #ffffff12;
		border: 1px solid #ffffff1f;
		border-radius: 10px;
		text-decoration: none;
		white-space: nowrap;
		cursor: pointer;
	}
	.bar button:hover,
	.bar a:hover {
		background: #ffffff1f;
		text-decoration: none;
	}
	.bar .on {
		color: var(--tone-ok);
		border-color: color-mix(in oklab, var(--tone-ok) 50%, transparent);
	}
	.dot {
		display: inline-block;
		flex: none;
		width: 8px;
		height: 8px;
		margin-right: 6px;
		border-radius: 50%;
		background: var(--tone-ok);
		vertical-align: baseline;
	}
	.bar .dot {
		margin: 0;
		background: #ffffff40;
	}
	.bar .on .dot {
		background: var(--tone-ok);
	}
	.dot.bad {
		background: var(--tone-bad);
	}

	/* The fold: one word at the right edge, on a row that keeps its height */
	.fold {
		display: flex;
		justify-content: flex-end;
		align-items: center;
		height: 2.2em;
	}
	.tags {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px;
	}
	.tag {
		padding: 0 8px;
		border: 1px solid #ffffff2a;
		border-radius: 999px;
		color: var(--text-muted);
		white-space: nowrap;
	}
	.heard textarea {
		display: block;
		width: 100%;
		box-sizing: border-box;
		margin: 0 0 0.2em;
		padding: 6px 8px;
		font: inherit;
		line-height: 1.4;
		resize: vertical;
		color: inherit;
		background: #ffffff0d;
		border: 1px solid #ffffff1a;
		border-radius: 6px;
	}

	/* The workbench whispers: smaller, muted, a breath below the facts.
	   water.css boxes every <details>; the builds' one is a plain line. */
	.dev {
		margin-top: 1.2em;
		font-size: 0.85em;
		color: var(--text-muted);
	}
	.dev code {
		font-size: 0.9em;
		white-space: nowrap;
	}
	.dev dd > code {
		white-space: normal;
		word-break: break-all;
	}
	.dev .hint code {
		padding: 0;
		background: none;
		color: inherit;
	}
	.dev details,
	.dev details[open] {
		display: block;
		margin: 0;
		padding: 0;
		background: none;
		border-radius: 0;
		overflow: visible;
	}
	.dev summary,
	.dev details[open] summary {
		margin: 0;
		padding: 0;
		background: none;
		cursor: pointer;
	}
	.build {
		margin-block: 0.2em;
	}
	.failed {
		color: var(--tone-bad);
		cursor: help;
	}
</style>
