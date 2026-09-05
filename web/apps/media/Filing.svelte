<script>
	/**
	 * Filing — the librarian's side of the inbox (docs/anchor.md, M5).
	 *
	 * Every entry here is ONE decision: a group of files the librarian is
	 * sure about ("3,012 by the day they were taken — file them?"), plus
	 * the unsure tail, reviewed one row at a time. Nothing moves until you
	 * say so, and the flow keeps provenance honest (see `./filing.js`):
	 * lanli answers *ops*, this page runs them against media with YOUR
	 * session, and a just-filed group offers one tap of Undo — media's
	 * history window inverting exactly the changes this page caused.
	 *
	 * A decision needs evidence, so every group opens: its rows, each with
	 * a thumb (the grid's pre-warmed rung), a Peek at the first 2 KB of a
	 * text-ish file, an Open (the lightbox, or the raw file), and a Why?
	 * that asks lanli for its verdict, reason and the folder sample it saw.
	 * All of it on demand — a closed group costs nothing. At the bottom,
	 * what the librarian passed on (`/lanli/left`), read-only.
	 */
	import { onMount } from "svelte";
	import { slide } from "svelte/transition";
	import { fetchE, fetchJson } from "@utils/network";
	import { bytes_to_pretty } from "@utils/utils";
	import notifications from "@stores/notifications";
	import { editing_id$ } from "./store";
	import {
		open_count,
		group_title,
		run_ops,
		rows_of,
		hidden_count,
		glyph_of,
		thumb_src,
		raw_href,
		peek_init,
		peek_of,
		has_thumb,
		can_peek,
		opens_in,
		size_label,
		sure_label,
		left_of,
		left_label,
	} from "./filing";

	/** The groups, `undefined` while asking, `null` when nobody answered. */
	let groups = undefined;
	/** What the librarian passed on; `[]` (hidden) until `/left` answers. */
	let left = [];
	let busy = false;
	/** Which groups are open. */
	let expanded = {};
	/** One-tap undo for what was just filed: key → {title, filed, seqs, ids}. */
	let undoable = {};
	/** Peeks by row id: {open, loading, text, binary, more, error}. */
	let peeks = {};
	/** Why? answers by row id: {open, loading, verdict, reason, confidence, listing, error}. */
	let whys = {};
	/** Thumbs that answered with nothing (a 204, a build that failed) — glyph instead. */
	let no_thumb = new Set();

	const get_json = (path) => fetchE(path).then((r) => r.json());
	const post_json = (path, body) => fetchJson(path, { body }).then((r) => r.json());

	async function load() {
		try {
			const v = await get_json("/lanli/proposals");
			groups = Array.isArray(v) ? v : [];
		} catch (e) {
			// Refused or nobody home — either way this page has nothing to
			// list; the strip that leads here won't render either.
			groups = null;
		}
		// The passed-on list is a side note: empty or failing, it just hides.
		left = await get_json("/lanli/left").then(left_of, () => []);
	}
	onMount(load);

	/**
	 * The one-accept path (shared as a contract with tavla's review tool):
	 * lanli flips + answers ops, we run them as you, the seqs are the undo.
	 */
	async function accept(key, title, body) {
		if (busy) return;
		busy = true;
		try {
			const a = await post_json("/lanli/proposals/accept", body);
			const done = await run_ops(a.ops, post_json);
			undoable = {
				...undoable,
				[key]: { title, filed: done.filed, seqs: done.seqs, ids: a.ids },
			};
			notifications.add(
				done.skipped.length
					? `Filed ${done.filed} — ${done.skipped.length} stayed put (their names were taken).`
					: `Filed ${done.filed}.`,
			);
		} catch (e) {
			notifications.addError(String(e));
		}
		busy = false;
		await load();
	}

	async function dismiss(body) {
		if (busy) return;
		busy = true;
		try {
			await post_json("/lanli/proposals/dismiss", body);
			notifications.add("Left alone — it won't come up again.");
		} catch (e) {
			notifications.addError(String(e));
		}
		busy = false;
		await load();
	}

	/** Media puts the files back; lanli remembers it was wrong. */
	async function undo(key) {
		const u = undoable[key];
		if (!u || busy) return;
		busy = true;
		try {
			if (u.seqs.length) await post_json("/media/tree/undo", { seqs: u.seqs });
			await post_json("/lanli/proposals/undone", { ids: u.ids }).catch(() => {});
			const { [key]: _, ...rest } = undoable;
			undoable = rest;
			notifications.add("Put back.");
		} catch (e) {
			notifications.addError(String(e));
		}
		busy = false;
		await load();
	}

	const toggle = (key) => (expanded = { ...expanded, [key]: !expanded[key] });

	/** The first 2 KB, once; after that Peek just folds and unfolds. */
	async function peek(row) {
		const cur = peeks[row.id];
		if (cur) {
			peeks = { ...peeks, [row.id]: { ...cur, open: !cur.open } };
			return;
		}
		peeks = { ...peeks, [row.id]: { open: true, loading: true } };
		try {
			const r = await fetchE(raw_href(row.media), peek_init());
			const text = await r.text();
			peeks = { ...peeks, [row.id]: { open: true, ...peek_of(text, r.status) } };
		} catch (e) {
			peeks = { ...peeks, [row.id]: { open: true, error: "Couldn't read it." } };
		}
	}

	/** The librarian's reasoning for one row, once; then fold/unfold. */
	async function why(row) {
		const cur = whys[row.id];
		if (cur) {
			whys = { ...whys, [row.id]: { ...cur, open: !cur.open } };
			return;
		}
		whys = { ...whys, [row.id]: { open: true, loading: true } };
		try {
			const v = await get_json(`/lanli/proposals/${row.id}`);
			whys = { ...whys, [row.id]: { open: true, ...v } };
		} catch (e) {
			whys = { ...whys, [row.id]: { open: true, error: "It couldn't say." } };
		}
	}

	const open_stage = (row) => ($editing_id$ = row.media);

	$: list = Array.isArray(groups) ? groups : [];
	$: waiting = open_count(list);
</script>

<!-- The island clips (`#island` is `overflow: hidden`, shell.scss) and every
     view scrolls its own `.main` — this page is no exception. -->
<div class="main">
	<div class="filing page serration-pad">
		<h2 class="notch-clear">Filing {waiting ? `(${waiting})` : ""}</h2>

		{#if groups === undefined}
			<p class="detail">Asking the librarian…</p>
		{:else if groups === null}
			<div class="tip fc">
				<span>The librarian isn't answering right now.</span>
				<button on:click={load}>Try again</button>
			</div>
		{:else}
			{#each Object.entries(undoable) as [key, u] (key)}
				<div class="entry done fr fac" transition:slide>
					<span style="flex-grow:1">
						Filed {u.filed} — {u.title}.
					</span>
					<button disabled={busy} on:click={() => undo(key)}>Undo</button>
				</div>
			{/each}

			{#if !list.length}
				{#if !Object.keys(undoable).length}
					<div class="tip fc">
						<span>Nothing waiting. I'll say when there is.</span>
					</div>
				{/if}
			{:else}
				<p class="detail">
					Nothing has moved — you decide. Filed things get one tap of Undo.
				</p>

				{#each list as g (g.batch)}
					{@const open = !!expanded[g.batch]}
					{@const hidden = hidden_count(g)}
					<div class="entry" transition:slide>
						<div class="head">
							<button
								class="chevron"
								aria-expanded={open}
								title={open ? "Fold" : "See the files"}
								on:click={() => toggle(g.batch)}
							>
								{open ? "▾" : "▸"}
							</button>
							<!-- svelte-ignore a11y-no-static-element-interactions -->
							<div
								class="lead"
								role="button"
								tabindex="0"
								on:click={() => toggle(g.batch)}
								on:keydown={(e) => e.key === "Enter" && toggle(g.batch)}
							>
								{#if g.count}
									{g.count.toLocaleString()}
									{g.count === 1 ? "file" : "files"}
								{:else}
									{g.unsure?.length ?? 0} it's not so sure about
								{/if}
								→ <b>{group_title(g)}</b>
								{#if g.why}<span class="detail"> · {g.why}</span>{/if}
								{#if g.count && g.unsure?.length}
									<span class="detail">
										· and {g.unsure.length} it's not so sure about
									</span>
								{/if}
							</div>
							<div class="acts">
								{#if g.count}
									<button
										disabled={busy}
										on:click={() =>
											accept(g.batch, group_title(g), { batch: g.batch })}
									>
										File them
									</button>
								{/if}
								<button
									class="quiet"
									disabled={busy}
									on:click={() => dismiss({ batch: g.batch })}
								>
									Leave them
								</button>
							</div>
						</div>

						{#if open}
							<div class="rows" transition:slide>
								{#if !rows_of(g).length}
									<p class="detail empty">
										I can't list these yet — the file rows come with the
										librarian's next update.
									</p>
								{/if}
								{#each rows_of(g) as row (row.id)}
									{@const p = peeks[row.id]}
									{@const w = whys[row.id]}
									<div class="row" class:unsure={row.unsure}>
										{#if has_thumb(row.kind) && !no_thumb.has(row.id)}
											<button
												class="thumb"
												title="Open"
												on:click={() => open_stage(row)}
											>
												<img
													src={thumb_src(row.media)}
													alt=""
													loading="lazy"
													on:error={() =>
														(no_thumb = new Set(no_thumb).add(row.id))}
												/>
											</button>
										{:else}
											<span class="thumb glyph" aria-hidden="true"
												>{glyph_of(row.kind)}</span
											>
										{/if}

										<div class="about">
											<div class="name">
												<b>{row.name ?? row.media}</b>
												{#if row.unsure}<span class="tag">not so sure</span>{/if}
											</div>
											{#if row.from}<div class="detail from">{row.from}</div>{/if}
											{#if row.to && row.to !== group_title(g)}
												<div class="detail">→ {row.to}</div>
											{/if}
											<div class="facts">
												{#if row.kind}<small>{row.kind}</small>{/if}
												{#if size_label(row.size, bytes_to_pretty)}
													<small>{size_label(row.size, bytes_to_pretty)}</small>
												{/if}
												{#if sure_label(row.confidence)}
													<small>{sure_label(row.confidence)}</small>
												{/if}
											</div>
											{#if row.caption}<p class="caption">{row.caption}</p>{/if}
											{#if row.unsure && row.why}<p class="why">{row.why}</p>{/if}

											<div class="tools">
												{#if can_peek(row.kind)}
													<button class="small" on:click={() => peek(row)}>
														{p?.open ? "Hide" : "Peek"}
													</button>
												{/if}
												{#if opens_in(row.kind) === "lightbox"}
													<button class="small" on:click={() => open_stage(row)}>
														Open
													</button>
												{:else}
													<!-- `target` keeps the shell's link delegator off it:
													     the raw file, in its own tab. -->
													<a
														href={raw_href(row.media)}
														target="_blank"
														rel="noopener"
														title="The file, exactly as it is"
													>
														<button class="small">Open</button>
													</a>
												{/if}
												<button class="small" on:click={() => why(row)}>
													{w?.open ? "Why? ▾" : "Why?"}
												</button>
												{#if row.unsure}
													<span class="spacer" />
													<button
														class="small"
														disabled={busy}
														on:click={() =>
															accept(row.id, row.to ?? group_title(g), {
																ids: [row.id],
															})}
													>
														File it
													</button>
													<button
														class="small quiet"
														disabled={busy}
														on:click={() => dismiss({ ids: [row.id] })}
													>
														Leave it
													</button>
												{/if}
											</div>

											{#if p?.open}
												<div class="evidence" transition:slide|local>
													{#if p.loading}
														<small>Reading…</small>
													{:else if p.error}
														<small>{p.error}</small>
													{:else if p.binary}
														<small>Not text — open it instead.</small>
													{:else}
														<pre class="peek">{p.text}</pre>
														{#if p.more}<small>…more in the file</small>{/if}
													{/if}
												</div>
											{/if}

											{#if w?.open}
												<div class="evidence" transition:slide|local>
													{#if w.loading}
														<small>Asking…</small>
													{:else if w.error}
														<small>{w.error}</small>
													{:else}
														{#if w.verdict}
															<p><small>Verdict:</small> {w.verdict}</p>
														{/if}
														{#if w.reason ?? row.why}
															<p><small>Because:</small> {w.reason ?? row.why}</p>
														{/if}
														{#if sure_label(w.confidence ?? row.confidence)}
															<p>
																<small>{sure_label(w.confidence ?? row.confidence)}</small>
																{#if row.rule}<small> · rule: {row.rule}</small>{/if}
															</p>
														{/if}
														{#if w.listing?.length}
															<p><small>What it saw in the folder:</small></p>
															<div class="listing">
																{#each w.listing as n}<code>{n}</code>{/each}
															</div>
														{/if}
													{/if}
												</div>
											{/if}
										</div>
									</div>
								{/each}
								{#if hidden}
									<p class="detail more">
										…and {hidden.toLocaleString()} more like these — File them takes
										those too.
									</p>
								{/if}
							</div>
						{/if}
					</div>
				{/each}
			{/if}

			{#if left.length}
				<details class="left">
					<summary>Left where they are ({left.length.toLocaleString()})</summary>
					<p class="detail">
						What I decided doesn't belong in your tree — build output, fixtures,
						junk. Nothing to do here, just so you know.
					</p>
					{#each left as item (item.path ?? item.name)}
						<div class="row">
							<span class="thumb glyph" aria-hidden="true"
								>{item.what === "dir" ? "📁" : "📄"}</span
							>
							<div class="about">
								<div class="name"><b>{item.name ?? item.path}</b></div>
								{#if item.path}<div class="detail from">{item.path}</div>{/if}
								<div class="facts">
									<small>{left_label(item)}</small>
									{#if sure_label(item.confidence)}
										<small>{sure_label(item.confidence)}</small>
									{/if}
								</div>
								{#if item.reason}<p class="why">{item.reason}</p>{/if}
							</div>
						</div>
					{/each}
				</details>
			{/if}
		{/if}
	</div>
</div>

<style>
	.main {
		position: absolute;
		inset: 0;
		overflow: auto;
	}
	.filing {
		padding-inline: 1em;
		padding-bottom: 40vh;
		--serration-gap: 1em;
		--notch-inset: 1em;
		max-width: 48rem;
	}
	.detail {
		opacity: 0.7;
		font-size: 0.85em;
		font-weight: normal;
	}
	.entry {
		border: 1px solid var(--border);
		border-radius: 10px;
		margin-block: 0.7em;
		overflow: hidden;
	}
	.entry.done {
		padding: 0.6em 1em;
		gap: 0.7em;
		background: var(--background-alt);
	}
	.head {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.5em;
		padding: 0.5em 0.7em 0.5em 0.4em;
		background: var(--background-alt);
	}
	.acts {
		display: flex;
		gap: 0.5em;
		flex: none;
	}
	@media (max-width: 640px) {
		.head {
			grid-template-columns: auto minmax(0, 1fr);
		}
		.acts {
			grid-column: 2;
		}
	}
	.empty {
		padding: 0.6em 0 0.2em;
		margin: 0;
	}
	.head button,
	.tools button,
	.entry.done button {
		margin: 0;
		flex: none;
	}
	.head .acts button {
		white-space: nowrap;
	}
	.quiet {
		opacity: 0.75;
	}
	/* The chevron and the sentence beside it are one handle: the group
	   opens from either, and neither looks like a form control. */
	.chevron,
	.lead {
		background: none;
		border: none;
		padding: 0.2em 0.3em;
		font-size: inherit;
		cursor: pointer;
	}
	.chevron {
		width: 1.6em;
		text-align: center;
		color: var(--text-muted);
	}
	.lead {
		min-width: 0;
		text-align: left;
		white-space: normal;
		overflow-wrap: anywhere;
		line-height: 1.35;
	}
	.rows {
		padding: 0 0.7em 0.5em;
	}
	.row {
		display: grid;
		grid-template-columns: 64px minmax(0, 1fr);
		gap: 0.7em;
		padding: 0.6em 0;
		border-top: 1px solid var(--border);
	}
	.row.unsure {
		background: linear-gradient(90deg, var(--background-alt), transparent 40%);
		margin-inline: -0.7em;
		padding-inline: 0.7em;
	}
	/* The thumb is the grid's rung squeezed into 64px — the same pixels the
	   library shows, so a photo is recognisable without leaving the page. */
	.thumb {
		width: 64px;
		height: 64px;
		margin: 0;
		padding: 0;
		border: 1px solid var(--border);
		border-radius: 6px;
		background: var(--background-alt);
		overflow: hidden;
		flex: none;
		cursor: pointer;
	}
	.thumb img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.thumb.glyph {
		display: flex;
		align-items: center;
		justify-content: center;
		font-size: 1.8em;
		cursor: default;
	}
	.about {
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 0.2em;
		overflow-wrap: anywhere;
	}
	.name {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
	}
	.from {
		color: var(--text-muted);
	}
	.facts {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 12px;
	}
	.facts small,
	.evidence small {
		opacity: 0.7;
	}
	/* The same pill Details' inspector wears — muted, outline, one word. */
	.tag {
		padding: 1px 10px;
		font-size: 0.8em;
		font-weight: normal;
		border: 1px solid var(--border);
		border-radius: 999px;
		color: var(--text-muted);
		white-space: nowrap;
	}
	.caption,
	.why {
		margin: 0;
		font-size: 0.9em;
	}
	.why {
		font-style: italic;
		opacity: 0.8;
		font-size: 0.85em;
	}
	.tools {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4em;
		margin-top: 0.2em;
	}
	.tools a {
		display: contents;
	}
	.small {
		padding: 2px 10px;
		font-size: 0.85em;
	}
	.spacer {
		flex: 1;
	}
	/* Evidence whispers: small type, the muted colour, fenced by a rule. */
	.evidence {
		margin-top: 0.3em;
		padding-top: 0.3em;
		border-top: 1px dashed var(--border);
		font-size: 0.85em;
		color: var(--text-muted);
		min-width: 0;
	}
	.evidence p {
		margin-block: 0.2em;
		color: var(--text-main);
	}
	/* The peek scrolls inside itself — a long line never widens the page. */
	.peek {
		margin: 0.2em 0;
		padding: 0.5em 0.7em;
		max-height: 14em;
		overflow: auto;
		font-size: 0.85em;
		line-height: 1.35;
		white-space: pre;
		background: var(--background-alt);
		border: 1px solid var(--border);
		border-radius: 6px;
		color: var(--text-main);
	}
	.listing {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 8px;
	}
	.listing code {
		font-size: 0.9em;
		overflow-wrap: anywhere;
	}
	.more {
		margin: 0.6em 0 0;
	}
	.left {
		margin-top: 1.5em;
	}
	.left summary {
		cursor: pointer;
		color: var(--text-muted);
	}
	.left .row {
		grid-template-columns: 40px minmax(0, 1fr);
	}
	.left .thumb {
		width: 40px;
		height: 40px;
		font-size: 1.3em;
	}
</style>
