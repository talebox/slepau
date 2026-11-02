<script>
	/**
	 * The Attic (docs/anchor.md, M2b; a room since wave 2d) — provenance
	 * and recovery, deliberately utilitarian. Your machines' files,
	 * browsed as the folders they came in: the home shows the machines
	 * themselves (`hosts/` is plumbing, never a room — `doors_of`), one
	 * folder listing at a time below, tap a file to open or download the
	 * original. Corridors — folders holding exactly one subfolder and
	 * nothing else — are folded into their row by the server (`tail`):
	 * one row walks straight to the first place a choice exists, the
	 * in-between folders one hover away (`dir_title`) and the crumb line
	 * folding its long middles the same way (`crumbs_shown`). Every
	 * crumb is a real folder, and standing anywhere is stable — the walk
	 * never yanks you elsewhere.
	 *
	 * Read-only, and light: rows carry a name, a size, a date and — for
	 * image/video kinds — a lazy thumbnail (`thumb_href` at `THUMB_SMALL`,
	 * the row's own 40px worth of pixels and not the flow's), derived by
	 * the server on the first look and answered `204` when a kind has none,
	 * which drops the row back to its glyph without error noise. Only
	 * loaded pages render, so a 100k dir never asks for 100k thumbs. A
	 * file is always a plain `<a download>` first. Kinds raw bytes can
	 * show (`preview_kind`) open inline instead on a plain tap; every
	 * modified click, middle click and long-press stays the browser's.
	 * The viewer stays on originals — thumbs are for rows.
	 *
	 * Big folders come one page at a time (`PAGE` rows) behind "Show more" —
	 * the list door pages by name, so a 100k-file folder never lands in one
	 * swap. The walk itself is lookups from the root, cached per mount.
	 */
	import { Link } from "routing";
	import { at } from "./base";
	import Loading from "@comps/Loading.svelte";
	import Modal from "@comps/Modal.svelte";
	import Player from "@comps/Player.svelte";
	import Empty from "./Empty.svelte";
	import Tabs from "./Tabs.svelte";
	import { fetchE } from "@utils/network";
	import { bytes_to_pretty } from "@utils/utils";
	import {
		PAGE,
		segments_of,
		doors_of,
		attic_path,
		crumbs_of,
		crumbs_shown,
		walk_of,
		tail_shown,
		dir_title,
		row_label,
		next_query,
		apply_page,
		preview_kind,
		preview_miss_note,
		row_emoji,
		pretty_mtime,
		THUMB_SMALL,
		thumb_href,
		thumb_missed,
		wants_thumb,
		walk_failure,
	} from "./attic";
	// The refused-read distinction is `views.js`'s own rule, spelled once
	import { load_state } from "./views";
	// A row's thumb and a picture's preview are `<img>` bodies — the element asks
	// for them, so they ride the core's loopback origin (`@utils/origin`); the
	// `<a download>` beside them keeps its door path, because a save sheet is the
	// core's errand and no element's.
	import { media_url } from "@utils/origin";

	/** The walk, from the route's splat (`attic/*rest`, `/machines` aliased), names joined by `/`.
	 * (The Route also passes `location`; like `All`, we don't declare it —
	 * the walk in `rest` is all we read.) */
	export let rest = "";

	let entries = [],
		more = false;
	let loading = true,
		loading_more = false,
		error = "",
		/** Whether asking again can change the answer (`walk_failure`): a
		 * refused door earns the button, a path that names nothing does not. */
		retry = false;
	let dir_id = "root";
	let scroller;
	/** Answers landing after another walk started are dropped. */
	let stamp = 0;

	/** Hashes whose thumb answered "nothing to show" (204, or a failed
	 * build): those rows keep their glyph. Reassigned to tell Svelte. */
	let no_thumb = new Set();
	/** Hashes whose thumb is still building (`202`) — or whose probe ran
	 * out: the glyph for now. Never in `no_thumb`: the cell claims nothing
	 * about the file, and a fresh mount asks again. */
	let missed = new Set();
	const thumb_miss = async (event, hash) => {
		const said = await thumb_missed(event);
		if (said === "none") no_thumb = new Set(no_thumb).add(hash);
		else if (said !== "ready") missed = new Set(missed).add(hash);
	};

	/** What's open in the viewer: `{ entry, kind, href }`, or nothing. */
	let preview = null;
	let preview_text;
	/** The door's answer when the preview's own bytes wouldn't load — a
	 * sentence, or nothing while a picture is up (see `preview_miss`). */
	let preview_said;
	const TEXT_CAP = 64 * 1024;

	/**
	 * Folders already walked to, by path — the way back up costs nothing.
	 * Lives with the mount, so nothing goes stale across sessions.
	 */
	const walked = new Map();

	$: segments = segments_of(rest);
	/** The rooms actually walked — home *is* the hosts room (attic.js). */
	$: doors = doors_of(segments);
	$: crumbs = crumbs_of(segments);
	/** The fold, and the tap that opens it — re-folds on every new walk. */
	let crumbs_open = false;
	$: shown_crumbs = crumbs_open ? crumbs : crumbs_shown(crumbs);
	$: load(doors);

	const get_json = (url, query) => fetchE(url, { query }).then((r) => r.json());

	const blob_href = (e) => `/kurji/blob/${e.blake3}`;

	/** `bytes_to_pretty` has no word for 0 — an empty file still has a size. */
	const pretty_size = (size) => bytes_to_pretty(size) ?? "0 B";

	/** Lookup segment by segment from the root; ids are stable, names walk. */
	async function resolve_dir(segments) {
		let id = "root",
			path = "";
		for (const name of segments) {
			path += "/" + name;
			let row = walked.get(path);
			if (!row) {
				row = await get_json(`/kurji/tree/${id}/lookup`, { name });
				walked.set(path, row);
			}
			id = row.id;
		}
		return id;
	}

	/**
	 * A listing told us ids for every dir row and every folded hop —
	 * remember them, so walking a link is one list call at its end,
	 * never a lookup per segment.
	 */
	function seed(doors, entries) {
		const base = doors.map((n) => "/" + n).join("");
		for (const e of entries) {
			if (e.kind !== "dir") continue;
			let path = base + "/" + e.name;
			walked.set(path, e);
			for (const h of e.tail ?? []) {
				path += "/" + h.name;
				walked.set(path, h);
			}
		}
	}

	async function load(doors) {
		const s = ++stamp;
		loading = true;
		loading_more = false;
		error = "";
		retry = false;
		entries = [];
		more = false;
		preview = null;
		if (scroller) scroller.scrollTop = 0;
		crumbs_open = false;
		try {
			const id = await resolve_dir(doors);
			const page = await get_json(`/kurji/tree/${id}/list`, next_query([]));
			if (s !== stamp) return;
			dir_id = id;
			({ entries, more } = apply_page([], page));
			seed(doors, entries);
		} catch (e) {
			if (s !== stamp) return;
			// The home before any ingest has no hosts/ room to walk into —
			// that 404 is an empty attic (the dacru hint below), not an error.
			const no_room_yet = !segments.length && load_state(e) === "gone";
			// Otherwise: a miss is the room's own sentence and carries no
			// retry; a refused door keeps the button that can change it
			// (`walk_failure` is that rule).
			if (!no_room_yet) ({ line: error, retry } = walk_failure(e, segments));
		}
		if (s === stamp) loading = false;
	}

	async function load_more() {
		if (loading_more || !more) return;
		loading_more = true;
		error = "";
		retry = false;
		const s = stamp;
		try {
			const page = await get_json(
				`/kurji/tree/${dir_id}/list`,
				next_query(entries),
			);
			if (s !== stamp) return;
			({ entries, more } = apply_page(entries, page));
			seed(doors, entries);
		} catch (e) {
			if (s !== stamp) return;
			({ line: error, retry } = walk_failure(e, segments));
			// A folder that is gone has no more pages to offer: drop the
			// button that could only ask the same unanswerable question.
			if (!retry) more = false;
		}
		if (s === stamp) loading_more = false;
	}

	/**
	 * A file row is a real `<a download>` — new-tab, save-as and middle
	 * click all keep working. Only a plain tap on something the browser
	 * can show inline is taken over.
	 */
	function open_file(ev, e) {
		const kind = preview_kind(e.name);
		if (!kind) return;
		if (ev.metaKey || ev.ctrlKey || ev.shiftKey || ev.altKey || ev.button !== 0)
			return;
		ev.preventDefault();
		show_preview(e, kind);
	}

	async function show_preview(e, kind) {
		preview = { entry: e, kind, href: blob_href(e) };
		preview_text = undefined;
		preview_said = undefined;
		if (kind !== "text") return;
		if (!e.size) {
			preview_text = "";
			return;
		}
		// The blob door honors single ranges: a huge log previews by its
		// first slice instead of arriving whole.
		const init =
			e.size > TEXT_CAP ? { headers: { Range: `bytes=0-${TEXT_CAP - 1}` } } : {};
		try {
			const text = await fetchE(blob_href(e), init).then((r) => r.text());
			if (preview?.entry === e) preview_text = text;
		} catch (err) {
			if (preview?.entry === e) preview_text = String(err);
		}
	}
	/** The preview's own door ask, for bytes that wouldn't load: hide the
	 * element while the answer is read (`thumb_missed` hides it and paints
	 * the blob it lands), then say what happened — a real `404` in the
	 * room's gone words, a refusal as itself (`preview_miss_note`). A
	 * landed picture un-hides and needs no words. */
	async function preview_miss(event, open) {
		const said = await thumb_missed(event);
		if (preview !== open) return;
		preview_said = preview_miss_note(said);
	}
</script>

<div class="main" bind:this={scroller}>
	<div class="toolbar serration-pad">
		<Tabs room="attic" />
		<!-- The context row — where the chips sit in the Library. Only once
		     you're inside a machine: the home is its own top, and the lens
		     above already names it. Every crumb is a real folder and clicking
		     one *stays* there; long middles fold behind the … (tap to ask). -->
		{#if segments.length}
			<nav class="crumbs notch-clear" aria-label="Where you are">
				{#each shown_crumbs as c, i (c.path)}
					{#if i}<span class="sep" aria-hidden="true">/</span>{/if}
					{#if c.gap}
						<button
							class="crumb gap"
							title="The folders in between"
							on:click={() => (crumbs_open = true)}>{c.name}</button
						>
					{:else if i < shown_crumbs.length - 1}
						<Link class="crumb" to={at(c.path)}>{c.name}</Link>
					{:else}
						<span class="crumb here" aria-current="page">{c.name}</span>
					{/if}
				{/each}
			</nav>
		{/if}
	</div>

	{#if loading}
		<div class="hint"><Loading size="48px" /></div>
	{:else if error && !entries.length}
		<div class="tip fc">
			<span>{error}</span>
			{#if retry}
				<button on:click={() => load(doors)}>Try again</button>
			{/if}
		</div>
	{:else if !entries.length}
		{#if segments.length <= 1}
			<Empty
				title="Nothing here yet — bring a machine's files over with dacru."
				emoji="🧳"
			/>
		{:else}
			<Empty title="Nothing in this folder" emoji="📁" />
		{/if}
	{:else}
		<div class="rows">
			{#each entries as e (e.name)}
				{#if e.kind === "dir"}
					<!-- The link walks the folded corridor whole — straight to the
					     first room with a choice; the hover title spells the full
					     walk for whoever asks. -->
					<Link
						class="row"
						to={at(attic_path(walk_of(doors, e)))}
						title={dir_title(e)}
					>
						<span class="glyph" aria-hidden="true">📁</span>
						<span class="name">
							{row_label(doors, e.name)}
							{#if e.tail?.length}
								<span class="tail"
									>{tail_shown(e.tail)
										.map((t) => `› ${t}`)
										.join(" ")}</span
								>
							{/if}
						</span>
						<span class="chev" aria-hidden="true">›</span>
					</Link>
				{:else if e.blake3}
					<a
						class="row"
						href={blob_href(e)}
						download={e.name}
						on:click={(ev) => open_file(ev, e)}
					>
						{#if wants_thumb(e) && !no_thumb.has(e.blake3) && !missed.has(e.blake3)}
							<img
								class="glyph thumb"
								src={media_url(thumb_href(e, THUMB_SMALL))}
								alt=""
								loading="lazy"
								on:error={(event) => thumb_miss(event, e.blake3)}
							/>
						{:else}
							<span class="glyph" aria-hidden="true">{row_emoji(e)}</span>
						{/if}
						<span class="name">{e.name}</span>
						<span class="meta">
							{pretty_size(e.size)}
							{#if e.mtime}<br /><small>{pretty_mtime(e.mtime)}</small>{/if}
						</span>
					</a>
				{:else}
					<div
						class="row inert"
						title={e.kind === "symlink"
							? "A link on the old machine — nothing to open here"
							: "Still on its way"}
					>
						<span class="glyph" aria-hidden="true">{row_emoji(e)}</span>
						<span class="name">{e.name}</span>
						<span class="meta">{pretty_size(e.size)}</span>
					</div>
				{/if}
			{/each}
		</div>
		{#if more}
			<div class="hint">
				{#if loading_more}
					<Loading size="32px" />
				{:else}
					<button class="more" on:click={load_more}>Show more</button>
				{/if}
			</div>
		{/if}
		{#if error}
			<div class="hint err">
				<span>{error}</span>
				{#if retry}
					<button on:click={load_more}>Try again</button>
				{/if}
			</div>
		{/if}
	{/if}
</div>

{#if preview}
	<Modal on_close={() => (preview = null)}>
		<div class="preview fc">
			<h3 class="pv-name">{preview.entry.name}</h3>
			{#if preview.kind === "image"}
				<!-- The original bytes, asked for the way the rows' thumbs are:
				     a failed load hides the element and asks the door why
				     (`thumb_missed` reads the status and paints the bytes when
				     they land) — never the browser's torn glyph and the file's
				     name over the modal. -->
				<img
					src={media_url(preview.href)}
					alt={preview.entry.name}
					on:error={(event) => preview_miss(event, preview)}
				/>
				{#if preview_said}<span class="pv-note">{preview_said}</span>{/if}
			{:else if preview.kind === "video"}
				<!-- The original bytes carry whatever they carry; there are no
				     captions to offer. The shell's one element plays it, so a
				     second video element cannot talk over the family's sound. -->
				<div class="pv-video">
					<Player
						src={preview.href}
						kind="video"
						title={preview.entry.name}
						label={preview.entry.name}
						name={preview.entry.name}
					/>
				</div>
			{:else if preview.kind === "audio"}
				<!-- The shell's element, not a bare `<audio controls>`: the Attic is
				     a view of the sound, and this strip is its transport (the same
				     pill the launcher carries under the identity card). -->
				<Player
					src={preview.href}
					name={preview.entry.name}
					title={preview.entry.name}
					label={preview.entry.name}
					preload="metadata"
				/>
			{:else if preview.kind === "text"}
				{#if preview_text === undefined}
					<Loading size="32px" />
				{:else}
					<pre>{preview_text}</pre>
					{#if preview.entry.size > TEXT_CAP}
						<span class="pv-note">The first 64 KB — download for the rest.</span>
					{/if}
				{/if}
			{/if}
			<div class="pv-actions">
				<a href={preview.href} download={preview.entry.name}>Download</a>
				<span class="pv-meta">
					{pretty_size(preview.entry.size)}{pretty_mtime(preview.entry.mtime)
						? ` · ${pretty_mtime(preview.entry.mtime)}`
						: ""}
				</span>
			</div>
		</div>
	</Modal>
{/if}

<style>
	.main {
		position: absolute;
		inset: 0;
		overflow: auto;
	}
	.toolbar {
		position: sticky;
		top: 0;
		z-index: 1;
		background: var(--background-body);
		/* 0: the active tab's underline is a segment of this border
		   (`Tabs.svelte`'s one grammar) */
		padding-bottom: 0;
		border-bottom: 1px solid var(--border);
	}
	/* One line that scrolls sideways when a walk gets deep — never wraps,
	   so the room below keeps its height on a phone. */
	.crumbs {
		display: flex;
		align-items: center;
		gap: 2px;
		overflow-x: auto;
		white-space: nowrap;
	}
	/* `:global`: the Link component renders the <a>, so it misses the
	   scope class; the parent gates the reach. Same for `.row` below. */
	.crumbs :global(.crumb) {
		padding: 10px 6px;
		color: var(--text-muted);
		text-decoration: none;
		flex: none;
	}
	.crumbs :global(a.crumb:hover) {
		color: var(--text-bright);
	}
	/* The fold is a button dressed as a crumb — no chrome, just the … */
	.gap {
		background: none;
		border: none;
		margin: 0;
		font-size: inherit;
		cursor: pointer;
	}
	.gap:hover {
		color: var(--text-bright);
	}
	.crumbs :global(.here) {
		color: var(--text-bright);
		font-weight: bold;
	}
	.sep {
		color: var(--text-muted);
		flex: none;
	}
	.rows {
		display: flex;
		flex-direction: column;
		padding-bottom: 1em;
	}
	.rows :global(.row) {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 48px;
		padding: 6px 12px;
		border-bottom: 1px solid var(--border);
		color: inherit;
		text-decoration: none;
	}
	.rows :global(a.row:hover) {
		background: var(--background-alt);
	}
	.glyph {
		flex: none;
		width: 40px;
		text-align: center;
	}
	/* A thumb sits in the glyph's slot: same width, so mixed rows align. */
	img.thumb {
		height: 40px;
		object-fit: cover;
		border-radius: 4px;
		background: var(--background-alt);
	}
	.name {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* The folded corridor rides its row quietly — the destination is the
	   name; the hallway is context. */
	.tail {
		color: var(--text-muted);
		font-size: 0.9em;
	}
	.meta {
		flex: none;
		text-align: right;
		color: var(--text-muted);
		font-size: 0.85em;
		line-height: 1.3;
	}
	.chev {
		flex: none;
		color: var(--text-muted);
		font-size: 1.2em;
	}
	.inert {
		opacity: 0.6;
	}
	.hint {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 1em;
		padding: 1.5em;
	}
	.err {
		color: var(--text-muted);
	}
	.more {
		padding: 10px 28px;
	}
	.preview {
		gap: 0.8em;
		text-align: center;
	}
	.pv-name {
		margin: 0;
		font-size: 1em;
		overflow-wrap: anywhere;
	}
	.preview img {
		max-width: 100%;
		max-height: 60vh;
	}
	/* The adopted picture has no scope class (`@comps/Player.svelte` styles it
	   through `:global`); the modal gives it a box worth growing into. */
	.pv-video {
		width: min(88vw, 62rem);
	}
	.pv-video :global(.player) {
		height: min(56vh, 32rem);
	}
	.preview pre {
		max-height: 55vh;
		overflow: auto;
		text-align: left;
		font-size: 0.85em;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.pv-note {
		color: var(--text-muted);
		font-size: 0.85em;
	}
	.pv-actions {
		display: flex;
		align-items: baseline;
		justify-content: center;
		gap: 1em;
	}
	.pv-meta {
		color: var(--text-muted);
		font-size: 0.85em;
	}
</style>
