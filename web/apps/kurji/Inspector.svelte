<!--
	The inspector: the lightbox's panel — a black column beside the stage
	past 900px, a translucent sheet that rides up over the picture on a
	phone. One labelled column, so no string outshouts the picture: its
	name, renameable where you read it; when, and where the bytes sit; the
	librarian's caption, then your words and a way to add one; what else it
	read or heard; who uses it; the measured facts; the workbench (id,
	builds, transform) whispering at the tail — and the three ways out
	last.

	Almost nothing here asks for anything by default: the date, your words
	and the transform are a word you tap first. The name is the exception —
	an input always open, because a rename is the one thing you came in here
	to fix (it used to be typed in a bar over the stage, and that bar is
gone). Text that may be any length is a Clamped, never a wall.

	It shows one whole item — the view, the librarian's word, the spots,
	who uses it — gathered by Details (`viewer.js`) and handed in as
	`item`; it fetches nothing of its own, so it never shows half a thing.
	A *refusing* librarian is one quiet line with the retry (`relook`),
	never a banner: a box with no lanli says nothing at all, and neither
	should this (`Index.svelte`'s voice rule). Details mounts it fresh per
	item, in step with the stage's landing, and it fades in; `item` is the
	previous item until the wanted one lands, and `ready` says whether it
	is ours yet.
-->
<script>
	import { createEventDispatcher } from "svelte"
	import { fade } from "svelte/transition"
	import { debounce } from "@utils/timeout"
	import { bytes_to_pretty } from "@utils/utils"
	import { share_origin } from "@utils/origin"
	import { fetchJson } from "@utils/network"
	import { app_href } from "@stores/registry"
	import { user_claims } from "@stores/user"
	import notifications from "@stores/notifications"
	import Clamped from "./Clamped.svelte"
	import Download from "@comps/Download.svelte"
	import { actions, make_query, snap$ } from "./store"
	import { at } from "./base"
	import { kind_of } from "@utils/media"
	import { cast_of } from "../talebox/stage.js"
	import { ask_cast, door$ } from "../talebox/cast.js"
	import { places_label, spot_path, spot_label } from "./refs"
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
		transcript_urls,
		when_of,
		when_in,
		without,
		WHEN_HINT,
	} from "./librarian"
	import { is_structured, known_words, tell_body, tell_hint } from "./tell"

	/** The item on show, whole: `{id, media, look, spots, used_by}` */
	export let item
	/** The item the lightbox wants — `item` is the previous one until it lands */
	export let id
	/** The transform the stage shows (and Copy link carries) — bound up */
	export let query = ""
	/** …and whether one is typed but not applied yet */
	export let pending = false
	/** Asks the librarian again about the item on show — a told word lands without a reload */
	export let relook = () => Promise.resolve()
	/** A placed ref's name, for the row's fold — asked when the fold opens,
	 *  so a record used in fifty chats is four asks, not fifty (`Details`) */
	export let name_of = () => Promise.resolve(null)
	/** The picture has turned and these facts are the last one's: fade until the new ones land */
	export let stale = false

	const dispatch = createEventDispatcher()
	const close = () => dispatch("close")
	$: media = item.media
	$: kind = kind_of(media)
	/** **The record's own cast verb and sentence** (`docs/vidni.md` §7.12):
	 *  `stage.js::cast_of` decides — a `play` for a sound (the bed), a `present`
	 *  for anything the stage draws over it — so the button and the screen can
	 *  never disagree about what a press means. */
	$: deed = cast_of(kind)
	$: look = item.look
	$: spots = item.spots ?? []
	$: used_by = item.used_by
	$: ready = media?.id === id
	// The whole transcript's two downloads — the row only ever holds the head
	$: transcripts = transcript_urls(media?.id)
	const me = user_claims.user
	// The name, the first field and the one always open. The input isn't
	// bound: while you type, it is the truth — the debounced patch's own
	// reply would otherwise snap the text back mid-word — so it's set by
	// hand when the record changes under an unfocused input. It turns in
	// step with the stage (`ready`, `stale`), never ahead of the picture.
	let name_input
	$: if (media && media.id === id && name_input && document.activeElement !== name_input)
		name_input.value = media.name ?? ""
	function on_name(e) {
		// Not while a walk's new view is in flight — `media` is still the
		// held previous item, and a rename would land on it
		if (media?.id !== id) return
		const name = e.target.value
		debounce(() => actions.media.patch({ id, name }), 200, id)
	}
	/** It is always open, so leaving it is a blur, not a closed state */
	const leave_name = () => name_input?.blur()
	/** A field you opened takes the caret */
	const focus = (el) => el.focus()
	/** Escape leaves a field, and only the field — the lightbox stays */
	const esc = (leave) => (e) => {
		if (e.key !== "Escape") return
		e.stopPropagation()
		leave()
	}

	$: told = look?.told ?? []
	// What it is, in a line: the look's caption, else what the file says
	// of itself (a track's title, artist, album)
	$: caption = look?.caption || look?.tagged || ""
	$: reads = reads_label(look?.seen_text)
	$: tags = look?.tags ?? []
	/** Tags past this many wait behind a "+N" */
	const TAGS = 8
	let all_tags = false

	/* "Used by" — every place a record sits, in the tags row's own idiom:
	   the count, the first few named, and the rest behind a `+N` that opens
	   them in place (`less` folds again). The names are asked when the fold
	   opens, not on the walk: a record used in fifty chats is four socket
	   asks, not fifty (`viewer.js::place_name`). `names` holds the ones this
	   panel asked; a place's own `title` is what `gather` named up front. */
	let all_places = false
	let naming = false
	let names = {}
	const key_of = (p) => `${p.service}\n${p.id}`
	$: places = all_places
		? [...(used_by?.shown ?? []), ...(used_by?.folded ?? [])]
		: (used_by?.shown ?? [])
	async function more_places() {
		all_places = !all_places
		if (!all_places || naming) return
		const asking = (used_by?.folded ?? []).filter((p) => !(key_of(p) in names))
		if (!asking.length) return
		naming = true
		const got = await Promise.all(asking.map(async (p) => [key_of(p), await name_of(p)]))
		names = { ...names, ...Object.fromEntries(got) }
		naming = false
	}
	/** A place's words: its name, a name still being asked for, or the honest
	 *  admission that it isn't yours to see — never nothing. */
	const label_of = (p, title) =>
		title === undefined
			? `a ${p.kind}`
			: title === null
				? `a ${p.kind} you can't see`
				: `“${title}”`
	/* The row's entries, label and all — a reactive statement, so a folded
	   name landing re-renders the row (the template only tracks values the
	   compiler can see this statement read: `names`, `places`, `used_by`). */
	$: entries = places.map((p) => {
		const title = key_of(p) in names ? names[key_of(p)] : p.title
		return { ...p, label: label_of(p, title) }
	})

	// Telling the librarian in your words, behind a word — the field opens
	// when you mean it. Where the words name something the box already
	// knows (a person, an event, a label in the snapshot's marks), they go
	// through `POST /kurji/correct`'s structured fields — the same door a
	// drop-in on a view uses (`slepau/kurji/src/db/views.rs`) — so
	// `/resolve {person}` finds them in every room; anything else is a
	// plain `POST /kurji/told` — a note search still finds, never a mark
	// the person didn't make. `tell.js` decides, and `tell_hint` says
	// which, under the field, before you send. A when in the words? The
	// page reads it, the librarian only when the page can't; the note kept
	// is the what — the sentence without its time words — and the date is
	// an offer, one tap away. A word comes back with `DELETE
	// /kurji/told/{id}` — your own only; the server says so if not.

	// The box's own words, for `tell.js` — the snapshot's marks, the
	// vocabulary the rail's strips and `/resolve` already answer for.
	$: known = known_words($snap$?.marks)
	let tell_open = false
	let tell_text = ""
	let telling = false
	let offer = null
	// Leaving it empty closes it again — Escape, or a click elsewhere
	function close_tell() {
		tell_open = false
		tell_text = ""
	}
	/** The note the page keeps from a sentence: the words without the ones
	 * that named a date the page can read (`when_in`). The hint under the
	 * field and the post read the same words — the librarian's own reading
	 * is only asked on Send, and can only drop words this one kept. */
	const tell_note = (text) => {
		const found = when_in(text)
		return found ? without(text, found.words) : text
	}
	async function tell() {
		const text = tell_text.trim()
		const b3 = ready && media.meta?.b3
		if (!text || telling || !b3) return
		telling = true
		try {
			const found = when_in(text)
			let date = found?.date ?? null
			let note = tell_note(text)
			if (!found) {
				const r = await fetchJson("/kurji/when", { body: { text } })
					.then((v) => v.json())
					.catch(() => null)
				date = r?.date ?? null
				if (r?.note) note = r.note
			}
			// One act, one door: structure when the words plainly name a word
			// the box knows, a note otherwise (`tell.js`) — the raw words ride
			// as the told's `text` either way. Two call sites, not a picked
			// string: the atlas reads the door off each one (`web/atlas`).
			const told = { b3s: [b3], ...tell_body(note, known) }
			if (is_structured(told)) await fetchJson("/kurji/correct", { body: told })
			else await fetchJson("/kurji/told", { body: told })
			close_tell()
			offer = date
			await relook()
		} catch (e) {
			notifications.addError(`Couldn't tell the librarian: ${e}`)
		}
		telling = false
	}
	function untell(told_id) {
		fetchJson(`/kurji/told/${told_id}`, { method: "DELETE" })
			.then(() => relook())
			.catch((e) => notifications.addError(`Couldn't take that back: ${e}`))
	}

	// The date: the one fact you may overrule. A day you pick is written at
	// **noon UTC**, so it survives every timezone; a date the *maker* set is a
	// moment, and reads in the reader's own day (`librarian.js::is_moment`).
	let date_editing = false
	let date_text = ""
	$: parsed = when_of(date_text)
	$: note = taken_note(media?.taken, look?.when_guess)
	// A guess, never a fact — the one thing this field must never let
	// blend in with a real date (`docs/lanli.md`, `when_guess`).
	$: guessed = !media?.taken && !!look?.when_guess
	function edit_date() {
		date_text = media.taken?.ts ? day_of(media.taken) : ""
		date_editing = true
	}
	const leave_date = () => (date_editing = false)
	function patch_taken(taken) {
		// The reply's own `media/{id}` ping refreshes the row
		fetchJson(`/kurji/kurji/${media.id}`, { method: "PATCH", body: { taken } })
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

	// Sharing. `shared` is a custody fact of its own now (docs/kurji.md) —
	// on any record, counted or not — so this just flips the bit; on
	// leaves other fields alone.
	const share = (on) => actions.media.patch({ id: media.id, shared: on })
	function copy_link() {
		// Copying a link IS meaning to share it — a checkbox would only ask
		// what the copy already said, so it flips on quietly. Absolute, from
		// `share_origin`: in the app the page's origin is the webview's,
		// which nobody else can open.
		if (!media.shared) share(true)
		const href = new URL(`/kurji/kurji/${media.id}${make_query(query)}`, share_origin()).href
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
	let heard_open = false
</script>

<aside class="inspector">
	<div class="facts" class:stale in:fade={{ duration: 320 }}>
		<dl class="lines">
			<dt>Name</dt>
			<dd class="field">
				<input
					class="name"
					placeholder="A name"
					title="Rename"
					bind:this={name_input}
					on:input={on_name}
					on:keydown={esc(leave_name)}
				/>
			</dd>
			<dt
				>When{#if guessed}<span
						class="q"
						title="A guess, not a fact — set the real date and it goes away.">?</span
					>{/if}</dt
			>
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
					{#if note}<small class="hint" class:approx={guessed}>{note}</small>{/if}
				{/if}
			</dd>
			{#if spots.length}
				<dt>From</dt>
				<dd>
					<a href={at(spot_path(spots[0]))} on:click={close}>{spot_label(spots[0])}</a>
					{#if spots.length > 1}<small class="muted">+{spots.length - 1}</small>{/if}
				</dd>
			{/if}

			<!-- The librarian's line on it, then yours under it — and the way to add one -->
			{#if caption}
				<dt>Caption</dt>
				<dd class="muted"><Clamped text={caption} /></dd>
			{/if}
			{#if look}
				<dt>Words</dt>
				<dd>
					{#each told as t (t.id)}
						<div class="word">
							<Clamped text="“{t.text}”" tail="— {by_label(t.by, me)}">
								{#if t.by === me}
									<button class="quiet" title="Take it back" on:click={() => untell(t.id)}>✕</button>
								{/if}
							</Clamped>
						</div>
					{/each}
					{#if tell_open}
						<form class="field" on:submit|preventDefault={tell}>
							<input
								placeholder="What, who, when…"
								maxlength="2000"
								bind:value={tell_text}
								use:focus
								on:keydown={esc(close_tell)}
								on:blur={() => tell_text.trim() || close_tell()}
							/>
							<button type="submit" disabled={!tell_text.trim() || telling}>Send</button>
						</form>
						{#if tell_text.trim()}
							<!-- Which door these words take, before Send — the same
							     `tell.js` rule the post runs -->
							<small class="hint">{tell_hint(tell_note(tell_text), known)}</small>
						{/if}
					{:else}
						<div class="acts">
							<button class="quiet act" on:click={() => (tell_open = true)}>Add a word</button>
							{#if offer}
								<button class="quiet act" on:click={take_offer}>Date it {offer}?</button>
							{/if}
						</div>
					{/if}
				</dd>
			{/if}
			{#if item.refused}
				<!-- Not the same fact as no librarian at all: a *missing* lanli is
				     silence (the box was never asked to have one — `Index.svelte`),
				     while a *refusing* one owes the reader the truth about why the
				     words above are absent. One quiet line, where they would have
				     been, with the retry the lightbox already carries (`relook`) —
				     never a banner, and never red. -->
				<dt>Librarian</dt>
				<dd class="muted">
					Holding off — the librarian asked for a beat.
					<button class="quiet act" on:click={() => relook()}>Try again</button>
				</dd>
			{/if}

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
				<!-- The row keeps only the **head** — `hear::TEXT_MAX` = 1500 chars,
				     two spoken minutes of a long video — while the artifact beside it
				     carries every word. A non-empty head is therefore the honest test
				     that a listen happened: the artifact and the head land together
				     (`pass::land_listen`), so no head, no words to offer. The two
				     downloads are the whole thing; this row is the head of it. -->
				<dt>Heard as</dt>
				<dd class="heard">
					{#if heard_open}
						<textarea readonly rows={heard_rows(look.heard)}>{look.heard}</textarea>
					{:else}
						<i>“{heard_excerpt(look.heard)}”</i>
					{/if}
					<div class="acts">
						{#if look.heard.length > HEARD_EXCERPT}
							<button class="quiet act" on:click={() => (heard_open = !heard_open)}
								>{heard_open ? "less" : "more of it"}</button
							>
						{/if}
					</div>
					<!-- The whole transcript, one strip with both saves in it: a save is a
					     control, and the pair stands apart from the row of words above so
					     neither is read as another way to open the head they are the rest
					     of. One box, two sides, one hairline between them — two boxes side
					     by side would be two buttons that look like a mistake.
					     (Real links, not a `window.open`: a save-as, a right-click and a
					     new tab are the browser's, and the doors answer with the record's
					     own name, so the file lands spelled.) -->
					<div class="gets">
						<Download
							boxed={false}
							href={transcripts.vtt}
							label="vtt"
							title="The whole transcript, cues and all"
						/>
						<Download
							boxed={false}
							href={transcripts.txt}
							label="txt"
							title="The whole transcript, as plain words"
						/>
					</div>
					{#if heard_open}
						<small class="hint">That is the head the record keeps — the downloads carry the rest.</small>
					{/if}
				</dd>
			{/if}
			{#if used_by?.count}
				<dt>Used by</dt>
				<dd class="used">
					<span class="count">{places_label(used_by.count)}</span>
					{#each entries as p, i (key_of(p))}{i ? ", " : ""}{#if p.path}<a
								href={app_href(p.service, p.path)}
								title="Open this {p.kind}">{p.label}</a
							>{:else}{p.label}{/if}{/each}
					{#if used_by.folded.length}
						<button class="quiet act" on:click={more_places}
							>{all_places ? "less" : `+${used_by.folded.length}`}</button
						>
					{/if}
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
					<div class="hash">hash <code>{media.meta.hash}</code></div>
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

		<!-- Last: the state you can flip, and the two ways out -->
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
				href="/kurji/kurji/{media.id}?raw=true"
				download={media.name || media.id}
				title="The original file, exactly as uploaded">Download</a
			>
			<!-- **The record's own cast press** (`docs/vidni.md` §7.12, §7.13):
			     the action row's one quiet button, binding *this* record — a picture,
			     a film, a document, a sound — and the sentence is `cast_of`'s. It is
			     the same act for every kind because the kind decides the verb. -->
			<button
				class="cast"
				title={`Cast on the screen — it ${deed.said}`}
				data-cast-page
				data-cast-record={media?.id ?? ""}
				data-cast-kind={kind}
				data-cast-title={media?.name ?? ""}
				data-cast-act={deed.act}
				data-cast-said={deed.said}
				disabled={!ready || !media?.id || !$door$}
				on:click={() => ask_cast({ record: media.id, kind, title: media.name ?? "" })}
				>Cast</button
			>
		</div>
	</div>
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
	/* The facts turn, the room doesn't: only the lines fade — in once the
	   picture has landed, out while they still belong to the last one — so
	   the column's black and the sheet's glass never blink between two
	   inspectors. */
	.facts {
		transition: opacity 0.2s ease;
	}
	.facts.stale {
		opacity: 0;
		pointer-events: none;
	}
	/* Beside the stage: a black column that scrolls on its own. Its first line
	   clears the machine's berth, which stands on this column's top border
	   (a half-disc 40px down, `Details.svelte`'s `berth`) — the one thing on
	   this screen the layout makes room for. */
	@media (min-width: 900px) {
		.inspector {
			min-height: 0;
			overflow-y: auto;
			padding: 48px 18px 28px 20px;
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

	/* Your words, one under the other, each a Clamped; the way to add one
	   under them */
	.word {
		margin-block: 0.15em;
	}
	.acts {
		display: flex;
		flex-wrap: wrap;
		gap: 0 1em;
		margin-top: 0.1em;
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
	/* The approximate band: a guess wears a soft dashed edge instead of
	   sitting as plain text, so it never reads as settled. */
	.hint.approx {
		display: inline-block;
		padding: 1px 8px;
		border: 1px dashed #ffffff2a;
		border-radius: 999px;
	}
	/* The question-mark head: on the "When" label itself, the moment the
	   date on show is a guess rather than a fact. Small on purpose — a
	   mark, not a badge. */
	.q {
		margin-left: 0.2em;
		font-style: normal;
		text-transform: none;
		letter-spacing: normal;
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

	/* Two rows of the same glass button — the state chip, the two ways out, and
	   the record's own cast press. A fourth column would squeeze `Link is live`
	   into an ellipsis on the desk's own width. */
	.bar {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 6px;
		margin: 1.2em 0 0.2em;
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

	/* "Used by": the count first — how many places, before which — then every
	   place as its own door, and the fold's own press in the tags' idiom. */
	.used .count {
		margin-right: 0.35em;
		color: var(--text-muted);
	}
	.used .count::after {
		content: " —";
	}
	.used button {
		margin-left: 0.35em;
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
	/* The two transcript saves: **one** strip with both in it (`@comps/Download`
	   bare, one hairline between), in the quiet register — a save is a control
	   here, not a word that happens to be a link. */
	.gets {
		display: flex;
		align-items: stretch;
		width: 100%;
		box-sizing: border-box;
		margin-top: 0.45em;
		border: 1px solid currentColor;
		border-radius: 6px;
		color: var(--text-muted);
		font-size: 0.88em;
	}
	.gets :global(a + a) {
		border-left: 1px solid currentColor;
	}
	.gets:hover {
		color: var(--text-main);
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
	.hash {
		margin-top: 0.3em;
	}
	.hash code {
		white-space: normal;
		word-break: break-all;
	}
	.failed {
		color: var(--tone-bad);
		cursor: help;
	}
</style>
