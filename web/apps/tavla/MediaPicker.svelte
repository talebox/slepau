<script>
	/**
	 * **Tavla's media picker** — the composer's attach surface, and tavla's own
	 * shape over kurji's listing door.
	 *
	 * The *rules* are shared (`@comps/picker.js`: what a listing asks, what it
	 * does with the answer, what a tap selects) and pure, so both islands can
	 * depend on them without either one's store riding along — the owner's
	 * ruling, 2026-10-09. What is tavla's own is the surface: `Modal` (the
	 * family's dialog, phone-`full`), a grid of the library's records drawn
	 * from the record alone, and the two roads a record can leave by — a
	 * chosen one becomes an attachment (`on_insert`), and a file can go up
	 * through the one upload door (`@stores/media`'s `post_many`).
	 *
	 * **The Upload button is the library's door, not the draft's.** It used to
	 * open the composer's hidden `<input type=file>`, whose files became
	 * attachments on the message at once: three files crossed, nothing was
	 * listed, and the picker never said a word (owner, 2026-11-08 — *shouldn't
	 * they show up in the picker first THEN allow me to pick them?*). Now the
	 * picker uploads through the one batch door every other uploader in the
	 * tree uses (`@stores/media::post_many` — one batch, one card, one
	 * `X-Batch`) and **nothing touches the draft**: the batch's own records
	 * land in the library, the listing on screen is asked again, and the
	 * just-landed tiles are selected — the person's next tap is Insert.
	 *
	 * The wire is `lib/library.js`, a small socket of tavla's own against
	 * kurji's listing stream — **not** kurji's store, which carries a snapshot,
	 * a pull and the runs a chat composer has no use for. `kurji/file_icons.js`
	 * and `kurji/views.js` are pure, and tavla already reads the former
	 * (`lib/media_band.js`).
	 */
	import { onDestroy } from "svelte"

	import Loading from "@comps/Loading.svelte"
	import Modal from "@comps/Modal.svelte"
	import {
		accepts,
		at_end,
		empty_line,
		first_ask,
		land,
		next_ask,
		refused_line,
		select_landed,
		toggle,
		unseen_line,
	} from "@comps/picker.js"
	import media from "@stores/media"
	import { uploaded_ids } from "@utils/uploads"
	import { poster_url } from "@utils/media"
	// A picker's face is an `<img>`, so its poster rung is asked over the core's
	// loopback origin (`@utils/origin::media_url`), not the scheme door.
	import { media_url } from "@utils/origin"
	import { debounce, debounce_clear } from "@utils/timeout"

	import { FAMILIES, OUTLINE, family_of } from "../kurji/file_icons.js"
	import { pin_home } from "../kurji/views.js"
	import { db, home_id$, views$ } from "./lib/library.js"

	/** The chosen records, whole and in the order they were tapped — what the
	 *  composer turns into attachments (`attach_records`). */
	export let on_insert = () => {}
	export let on_close = () => {}

	/** The field's own settle — one key, this surface (`Search.svelte`'s own
	 *  250 ms: a keystroke asks when it stops, never once per letter). */
	const KEY = "media-picker"
	const SETTLE_MS = 250

	/** The view this listing answers: the home view's, or whichever of the
	 *  person's own views the row is on. */
	let asked
	/** One list, whatever the question: what the box last answered. */
	let items = []
	let done = false
	/** Has any page landed? Until one has, the list is unanswered, not empty. */
	let landed = false
	let asking = false
	/** The door's own refusal, when it made one (`@comps/picker.js::empty_line`). */
	let said = ""
	let query = ""
	let selected = []
	/** The batch's own records (**ids only**: a page hands equal records, not
	 *  the same objects) while the fresh page that will carry them is out.
	 *  `take` turns them into a selection the moment that page lands. */
	let pending = []
	/** The last batch's refusals, `{name, why}` — the picker says which file
	 *  the card only counted (`refused_line`). */
	let failed = []
	/** What the batch's page said when it did not carry all of it. */
	let unseen = ""
	/** Records the box could not picture: the family mark stands instead of a
	 *  torn-image glyph (`UserImg.svelte`'s rule, one component over). */
	let broken = []
	let unsub
	/** The library's own file door — this picker's hidden input, which is the
	 *  Upload button's whole of it. */
	let file

	/** The person's own saved questions, the home view first (`pin_home`, the
	 *  tabs' own rule) — the picker browses views, not a second kind of shelf. */
	let views = []
	$: views = (({ home, rest }) => [home, ...rest].filter(Boolean))(pin_home($views$))
	// The home view's id, and only a *change* of it opens the listing again —
	// a rename leaves the id alone and must not yank the person's own pick.
	let home
	$: if ($home_id$ && $home_id$ !== home) {
		home = $home_id$
		open(home)
	}

	/**
	 * Take a view's own page: the view's id names the resource, and the
	 * subscription's ask is the question the picker opens on (no words, one
	 * page). A ping re-asks it, so a library that moved under the picker is a
	 * fresh listing. `keep` holds the selection across a change of view.
	 */
	function open(id, keep = false) {
		unsub?.()
		debounce_clear(KEY)
		asked = id
		items = []
		done = false
		landed = false
		asking = false
		said = ""
		query = ""
		// The listing is a new question; the batch's own news is not. A batch
		// still waiting for its page keeps waiting (its records are chosen out of
		// whatever page answers), and a refusal stays true wherever the person
		// browses — only the note about *this* listing goes.
		unseen = ""
		if (!keep) selected = []
		unsub = db
			.subscribeTo(`views/${asked}/paged`, {
				request_on: "subscription",
				value: JSON.stringify(first_ask("")),
			})
			.subscribe(take)
	}

	/** A page lands on the subscription whichever ask it answers (one resource,
	 *  many askers): this list takes only the ones answering the question on
	 *  screen. */
	function take(page) {
		if (!accepts(page, query)) return
		items = land(items, page)
		done = at_end(page)
		landed = true
		// `complete: false` is the door's honesty line: a subset is never
		// presented as the page, and the silence is never presented as an end.
		said = page.complete === false ? (page.reason ?? "") : ""
		asking = false
		// **The batch's page is here.** The records it carries are chosen, the
		// way a tap would have chosen them, and what the page could not carry
		// says why above the grid (`unseen_line`).
		if (pending.length) {
			selected = select_landed(selected, items, pending)
			unseen = unseen_line(pending, items, query)
			pending = []
		}
	}

	/** Ask the question the picker is showing — its first page (`reset`: the
	 *  words changed) or the next page of the list in hand. */
	function ask(reset = false) {
		if (!asked) return
		if (asking && !reset) return
		const ask = reset ? first_ask(query) : next_ask(items, done, query)
		if (!ask) return
		said = ""
		// A change of question is not the batch's page any more: the note about
		// what it could not show was about the old one. A refusal stays — the
		// file really did not land — until the next batch.
		if (reset && !pending.length) unseen = ""
		asking = true
		db.send(
			{ resource: `views/${asked}/paged`, value: JSON.stringify(ask) },
			undefined,
			(why) => {
				asking = false
				said = typeof why === "string" ? why : ""
				// A refused question is not a list: the rows that answered the
				// old one go, and the refusal stands alone.
				if (reset) {
					items = []
					done = true
					landed = true
				}
			}
		)
	}

	function settle() {
		debounce(() => ask(true), SETTLE_MS, KEY)
	}

	/**
	 * **The picker's own Upload: the one batch door, and the library — never the
	 * draft.** `post_many` is what every other uploader in the tree calls
	 * (`apps/kurji/Index.svelte`, `apps/chunk/pages/Edit.svelte`): one batch,
	 * one card in the notification stack, one `X-Batch`, and the records that
	 * landed as its answer. Nothing here is attached to the message; the batch
	 * is the library's, and the person's next act is a tap on a tile.
	 *
	 * The listing is asked again — **exactly what the stream's own ping would
	 * do** (`lib/library.js`'s `maybe_request_update` re-asks the
	 * subscription's own first page), so the order is the box's and a second
	 * ordering rule is never invented here. The batch is then selected by
	 * `select_landed`, out of that page.
	 */
	function upload(e) {
		const files = Array.from(e.target.files ?? [])
		// Clearing it lets the same file be picked twice in a row.
		e.target.value = ""
		if (!files.length) return
		failed = []
		unseen = ""
		// The door's per-file report: the drop it was handed back by identity, so
		// a failure names its own file (`@stores/media`'s `on_file`). A failed
		// file is never silent — the card counts it, this says which and why.
		const report = (drop, _record, error) => {
			if (error) failed = [...failed, { name: drop?.file?.name ?? drop?.name ?? "", why: error }]
		}
		media.post_many(files, undefined, report).then((records) => {
			pending = uploaded_ids(records)
			if (pending.length) ask(true)
		})
	}

	/** The grid's floor: another page when the hand reaches the end. */
	function more(e) {
		const el = e.target
		if (el.scrollTop + el.clientHeight + 8 < el.scrollHeight) return
		ask()
	}

	function pick(item) {
		selected = toggle(selected, item)
	}

	/** The record's own family mark and hue (`file_icons.js`'s one map). */
	const family_of_item = (item) => FAMILIES[family_of(item?.meta?.type, item?.name)]
	/** A recording's picture is a **strip** (the waveform's own 5:2) and the cell
	 *  is a square: cropping it to fit was a zoom into a few bars of wave — the
	 *  clip's shape became a sawtooth nobody could read (owner's eye, 2026-11-02).
	 *  The strip keeps its own shape inside the cell instead. */
	const strip_of = (item) => family_of(item?.meta?.type, item?.name) === "audio"
	const tint_of = (item) => {
		const hue = family_of_item(item).hue
		return hue == null ? "" : `color: oklch(0.68 0.14 ${hue})`
	}

	onDestroy(() => {
		unsub?.()
		debounce_clear(KEY)
	})
</script>

<Modal {on_close} full>
	<div class="picker">
		<header class="head">
			<button class="icon" title="Close" aria-label="Close" on:click={on_close}>×</button>
			<h2>Insert media</h2>
			<button class="icon" title="Upload" aria-label="Upload" on:click={() => file?.click()}>
				<svg fill="currentColor" viewBox="0 0 16 16" aria-hidden="true">
					<path
						d="M.5 9.9a.5.5 0 0 1 .5.5v2.5a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-2.5a.5.5 0 0 1 1 0v2.5a2 2 0 0 1-2 2H2a2 2 0 0 1-2-2v-2.5a.5.5 0 0 1 .5-.5z"
					/>
					<path
						d="M7.646 1.146a.5.5 0 0 1 .708 0l3 3a.5.5 0 0 1-.708.708L8.5 2.707V11.5a.5.5 0 0 1-1 0V2.707L5.354 4.854a.5.5 0 1 1-.708-.708l3-3z"
					/>
				</svg>
			</button>
			<!-- The library's own file door: this button opens it, and a picked
			     batch crosses through `@stores/media::post_many` (`upload`). The
			     draft is not on this road at all. -->
			<input
				class="file"
				type="file"
				multiple
				bind:this={file}
				on:change={upload}
				tabindex="-1"
				aria-hidden="true"
			/>
			<button class="insert" disabled={!selected.length} on:click={() => on_insert(selected)}>
				Insert{selected.length ? ` ${selected.length}` : ""}
			</button>
		</header>

		<div class="find">
			<input
				class="words"
				type="search"
				bind:value={query}
				on:input={settle}
				placeholder="Search media…"
				autocomplete="off"
				autocapitalize="off"
				spellcheck="false"
				aria-label="Search media"
			/>
			{#if asking}
				<Loading size="1.2em" />
			{/if}
		</div>

		<!-- **The ways into the library are the person's own** (`docs/room.md`):
		     a view is a saved question over the library, so the picker browses
		     theirs instead of minting a shelf of its own. -->
		{#if views.length > 1}
			<div class="views" role="group" aria-label="Which view">
				{#each views as view (view.id)}
					<button
						class="lens"
						class:active={asked === view.id}
						aria-pressed={asked === view.id}
						title={view.name}
						on:click={() => open(view.id, true)}
					>
						{view.name}
					</button>
				{/each}
			</div>
		{/if}

		<!-- The door's own sentence keeps its home above the grid, and the count
		     rides with it; a refusal is never silence (`empty_line`). The
		     batch's own news comes first: a file that never landed, then a
		     landed record the listing on screen does not carry. -->
		{#if refused_line(failed) || unseen || said || items.length}
			<p class="hint" class:bad={!!(refused_line(failed) || unseen || said)}>
				{refused_line(failed) || unseen || said || `${items.length} shown`}
			</p>
		{/if}

		<div class="tiles" on:scroll={more}>
			{#each items as item (item.id)}
				<!-- The tile is the control: one box to aim at, and the record's
				     own name for a reader who cannot see it. -->
				<div
					class="tile"
					class:selected={selected.some((m) => m.id === item.id)}
					role="button"
					tabindex="0"
					aria-pressed={selected.some((m) => m.id === item.id)}
					title={item.name ?? item.id}
					on:click={() => pick(item)}
					on:keydown={(e) => {
						if (e.key === "Enter" || e.key === " ") {
							e.preventDefault()
							pick(item)
						}
					}}
				>
					<!-- **The record's own mark, always underneath.** The picture
					     lands over it; a record the box cannot picture keeps the
					     family's mark instead of a hole. -->
					<svg
						class="mark"
						style={tint_of(item)}
						viewBox="0 0 24 24"
						fill="none"
						stroke="currentColor"
						stroke-width="1.5"
						stroke-linecap="round"
						stroke-linejoin="round"
						aria-hidden="true"
					>
						{#each OUTLINE as d}<path {d} />{/each}
						{#each family_of_item(item).glyph as d}<path {d} />{/each}
					</svg>
					{#if !broken.includes(item.id)}
						<div class="face" class:strip={strip_of(item)}>
							<img
								src={media_url(poster_url(item))}
								alt={item.name ?? item.id}
								loading="lazy"
								on:error={() => (broken = [...broken, item.id])}
							/>
						</div>
					{/if}
				</div>
			{/each}
			{#if !landed || (!items.length && asking)}
				<p class="empty"><Loading size="2em" /></p>
			{:else if !items.length}
				<p class="empty">{empty_line(query, said)}</p>
			{/if}
		</div>
	</div>
</Modal>

<style>
	.picker {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
		height: 100%;
		min-height: 0;
		color: var(--text-main);
	}

	/* The sheet's own chrome holds its height; only the grid flexes. */
	.head,
	.find,
	.views,
	.hint {
		flex: none;
	}

	.head {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}
	.head h2 {
		flex: 1;
		margin: 0;
		font-size: 1.05em;
		font-weight: 600;
		color: var(--text-bright);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	button.icon {
		flex: none;
		display: flex;
		align-items: center;
		justify-content: center;
		width: 2.2rem;
		height: 2.2rem;
		padding: 0.55rem;
		margin: 0;
		border: 1px solid var(--border);
		border-radius: 8px;
		background: var(--background);
		color: var(--text-main);
		font-size: 1.2rem;
		line-height: 1;
		cursor: pointer;
	}
	button.icon:hover {
		color: var(--text-bright);
	}
	/* The upload door's own control, never painted: the button above is the
	   only hand that reaches it, and the files it carries go out as one batch
	   (`@stores/media`'s `post_many`) — to the library, never to the draft. */
	.file {
		position: absolute;
		width: 1px;
		height: 1px;
		opacity: 0;
		pointer-events: none;
	}

	.find {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}
	.words {
		flex: 1;
		min-width: 0;
		margin: 0;
		padding: 0.5em 0.7em;
		font-size: 1em;
		border-radius: 8px;
		background: var(--background);
	}

	/* The views row: the room's own tab grammar, one notch quieter. */
	.views {
		display: flex;
		align-items: stretch;
		gap: 0.25rem;
		overflow-x: auto;
	}
	.lens {
		flex: none;
		margin: 0;
		padding: 0.3em 0.7em;
		font-size: 0.9em;
		border: none;
		border-radius: 0;
		border-bottom: 2px solid transparent;
		background: none;
		color: var(--text-muted);
		white-space: nowrap;
		cursor: pointer;
	}
	.lens:hover {
		color: var(--text-bright);
	}
	.lens.active {
		color: var(--text-bright);
		font-weight: bold;
		border-bottom-color: var(--selection);
	}

	.tiles {
		flex: 1 1 auto;
		min-height: 0;
		/* The plate's own height is the dialog's, so on a desk the grid takes a
		   bound of its own and the head stays put; under a finger the surface is
		   the screen and the grid takes what is left. */
		max-height: min(58vh, 28rem);
		overflow-y: auto;
		overflow-x: hidden;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(6rem, 1fr));
		grid-auto-rows: 6rem;
		gap: 4px;
		align-content: start;
	}
	@media (pointer: coarse) {
		.picker {
			padding: calc(env(safe-area-inset-top, 0px) + 0.5rem) 0.5rem
				calc(env(safe-area-inset-bottom, 0px) + 0.5rem);
		}
		.tiles {
			max-height: none;
			/* The grid is the surface's own bottom now; keep its last row clear
			   of the machine's gear berth. */
			padding-bottom: max(44px, var(--gear-notch-h, 0px));
		}
	}

	/* A square the grid owns. The rings stand over the picture, where a
	   full-bleed poster cannot hide them. */
	.tile {
		position: relative;
		min-width: 0;
		overflow: hidden;
		border-radius: 6px;
		background: var(--background-alt);
		cursor: pointer;
	}
	.tile::before {
		content: "";
		position: absolute;
		inset: 0;
		z-index: 2;
		pointer-events: none;
	}
	.tile:hover::before {
		outline: 2px solid var(--focus);
		outline-offset: -2px;
	}
	.tile.selected::after {
		content: "";
		position: absolute;
		inset: 0;
		z-index: 2;
		outline: 3px solid var(--tone-ok);
		outline-offset: -3px;
		pointer-events: none;
	}
	.tile:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: -2px;
	}
	.mark {
		position: absolute;
		inset: 0;
		z-index: 0;
		margin: auto;
		width: 40%;
		height: 40%;
		color: var(--text-muted);
	}
	.face {
		position: absolute;
		inset: 0;
		z-index: 1;
	}
	.face img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	/* A recording keeps the shape of its wave: the strip is 5:2 and the cell is a
	   square, so `cover` was a crop into the middle of the envelope. */
	.face.strip img {
		object-fit: contain;
	}

	.empty {
		grid-column: 1 / -1;
		margin: 1.5rem 0.25rem;
		color: var(--text-muted);
	}

	.hint {
		margin: 0;
		font-size: 0.85em;
		color: var(--text-muted);
	}
	.hint.bad {
		color: var(--tone-bad);
	}

	.insert {
		flex: none;
		margin: 0;
		padding: 0.45em 1em;
		border-radius: 8px;
		border: 1px solid var(--selection);
		background: var(--selection);
		color: var(--text-bright);
		cursor: pointer;
	}
	.insert:disabled {
		border-color: var(--border);
		background: none;
		color: var(--text-muted);
		cursor: default;
	}
</style>
