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
	 *
	 * Some groups are a QUESTION instead (`kind: "question"`): a batch of
	 * files that came in together with no date, where the librarian asks
	 * "When was this?" once for all of them. You answer with a year (a
	 * month or a day if you have it) and maybe a word; the ops that come
	 * back date them (`PATCH /media/media/{id}`, still as you), and the
	 * Undo is the `undo_ops` the same reply carries.
	 *
	 * And some are a RECEIPT (`kind: "receipt"`): what the librarian did
	 * alone — dated pictures filed by their day — shown like any card, the
	 * rows and where each went one tap away. Nothing to answer: Undo puts
	 * it all back, Got it puts the receipt away (`/lanli/proposals/seen`),
	 * and one left unread folds away on its own after a week.
	 */
	import { onMount, onDestroy } from "svelte";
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
		is_question,
		is_receipt,
		is_yes_no,
		lead_of,
		names_line,
		hint_of,
		place_in,
		place_shown,
		place_answer,
		reply_body,
		targets_in,
		targets_line,
		when_in,
		without,
		batch_answer,
		dated_line,
	} from "./filing";

	/** The groups, `undefined` while asking, `null` when nobody answered. */
	let groups = undefined;
	/** What the librarian passed on; `[]` (hidden) until `/left` answers. */
	let left = [];
	let busy = false;
	/** Which groups are open. */
	let expanded = {};
	/**
	 * One-tap undo for what was just done: key → {title, filed, seqs, ids}
	 * for a filing (media's journal puts it back), {title, dated, undo_ops}
	 * for a batch (the librarian's own inverse, run as you).
	 */
	let undoable = {};
	/** What you've typed for each batch, by batch: {when, text}. */
	let answers = {};
	/** `when`: the sentence; `read`: the librarian's reading of it, when asked. */
	const NO_ANSWER = { when: "", read: null };
	/** Rows shown per open group before "show more"; a dozen decides most. */
	const PAGE_ROWS = 12;
	/** How many rows each open group shows, by batch key. */
	let shown = {};
	const answer_of = (batch) => answers[batch] ?? NO_ANSWER;
	const set_answer = (batch, part) =>
		(answers = { ...answers, [batch]: { ...answer_of(batch), ...part } });

	/** One word is a place when the librarian asked where. */
	const bare_ok = (g) => g?.answer?.type === "label";
	/**
	 * The librarian reads the sentence one second after typing stops — and
	 * only when the page's own parser found neither a when nor a where in
	 * it. Its reading shows under the field as a suggestion; Save is what
	 * agrees to it. Save never waits for it: pressed mid-reading, the words
	 * go as they are, and the reading is dropped.
	 */
	let read_timers = {};
	function typed(g, when) {
		const batch = g.batch;
		set_answer(batch, { when, read: null });
		clearTimeout(read_timers[batch]);
		const sentence = when.trim();
		if (!sentence || when_in(sentence) || place_in(sentence, bare_ok(g))) return;
		read_timers[batch] = setTimeout(async () => {
			set_answer(batch, { read: { reading: true } });
			let read = { date: null, place: null, note: null, asked: true };
			try {
				const r = await post_json("/lanli/when", { text: sentence });
				read = {
					date: r?.date ?? null,
					place: r?.place ?? null,
					note: r?.note ?? null,
					asked: true,
				};
			} catch {
				// no model, or it didn't answer: nothing read, the words still keep
			}
			// Still the same sentence? Typing on invalidates the reading.
			if (answer_of(batch).when.trim() === sentence) set_answer(batch, { read });
		}, 1000);
	}
	/** Peeks by row id: {open, loading, text, binary, more, error}. */
	let peeks = {};
	/** Why? answers by row id: {open, loading, verdict, reason, confidence, listing, error}. */
	let whys = {};
	/** Thumbs that answered with nothing (a 204, a build that failed) — glyph instead. */
	let no_thumb = new Set();
	/** A card's contact sheet: the first few rows a thumb can show. */
	const sheet_of = (g) =>
		(g.sample ?? g.rows ?? [])
			.filter((r) => has_thumb(r.kind) && r.media && !no_thumb.has(r.id))
			.slice(0, 6);

	const get_json = (path) => fetchE(path).then((r) => r.json());
	const post_json = (path, body) => fetchJson(path, { body }).then((r) => r.json());
	/** A `taken` op's door: media's own PATCH, nothing to read back. */
	const patch_json = (path, body) => fetchJson(path, { method: "PATCH", body });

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
	// A reply comes back as a fresh card once the librarian has thought
	// again — seconds to a minute — so the page looks in now and then
	let poll;
	onMount(() => {
		load();
		poll = setInterval(load, 20_000);
	});
	onDestroy(() => clearInterval(poll));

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

	/**
	 * The one field's Save, on any card. What the page (or the librarian)
	 * read out of the words decides: a place files the card there, as
	 * you — the librarian's place overruled, the unsure tail included; a
	 * date, on a question, dates the members; anything else is a word back
	 * — the card comes down and the librarian thinks again with your words
	 * in front of it.
	 */
	async function answer(g) {
		if (busy) return;
		clearTimeout(read_timers[g.batch]);
		const { when, read } = answer_of(g.batch);
		const sentence = when.trim();
		if (!sentence) return;
		const found_place = place_in(sentence, bare_ok(g));
		const place = found_place?.place ?? read?.place ?? null;
		const found_when = when_in(sentence);
		const date = is_question(g) ? (found_when?.date ?? read?.date ?? null) : null;
		busy = true;
		try {
			if (place) {
				// The note is the sentence without its place words — nothing
				// when that was all it said
				const rest = found_place ? without(sentence, found_place.words) : (read?.note ?? "");
				const note = found_place && found_place.words === sentence ? "" : rest;
				// Named rows go alone; the whole card otherwise
				const rows = rows_of(g);
				const targets = targets_in(sentence, rows, found_place ?? read);
				const ids = targets.length && targets.length < rows.length ? targets.map((r) => r.id) : [];
				const a = await post_json(
					"/lanli/proposals/accept",
					place_answer(g.batch, place, note, ids),
				);
				const done = await run_ops(a.ops, post_json);
				const key = ids.length ? `${g.batch}/${ids[0]}` : g.batch;
				undoable = {
					...undoable,
					[key]: { title: place_shown(place), filed: done.filed, seqs: done.seqs, ids: a.ids },
				};
				notifications.add(
					done.skipped.length
						? `Filed ${done.filed} — ${done.skipped.length} stayed put (their names were taken).`
						: `Filed ${done.filed} → ${place_shown(place)}.`,
				);
			} else if (date) {
				const note = found_when ? without(sentence, found_when.words) : (read?.note ?? sentence);
				const a = await post_json(
					"/lanli/proposals/accept",
					batch_answer(g.batch, date, note),
				);
				const done = await run_ops(a.ops, post_json, patch_json);
				undoable = {
					...undoable,
					[g.batch]: {
						title: group_title(g),
						dated: done.dated,
						undo_ops: a.undo_ops ?? [],
					},
				};
				notifications.add(dated_line(done));
			} else {
				await post_json("/lanli/proposals/reply", reply_body(g.batch, sentence));
				notifications.add("Got it — I'll think again.");
			}
			set_answer(g.batch, { when: "", read: null });
		} catch (e) {
			notifications.addError(String(e));
		}
		busy = false;
		await load();
	}

	/** A yes/no card's answer: leave the place alone, or look closer. */
	async function answer_yes(g, yes) {
		if (busy) return;
		busy = true;
		try {
			await post_json("/lanli/proposals/accept", { group: g.batch, answer: { yes } });
			notifications.add(yes ? "Left alone." : "Noted — I'll look closer.");
		} catch (e) {
			notifications.addError(String(e));
		}
		busy = false;
		await load();
	}

	/** A receipt read: off the list, and off the home strip with it. */
	async function seen(g) {
		if (busy) return;
		busy = true;
		try {
			await post_json("/lanli/proposals/seen", { group: g.batch });
		} catch (e) {
			notifications.addError(String(e));
		}
		busy = false;
		await load();
	}

	/** A receipt's undo: the librarian puts back what it filed itself. */
	async function undo_receipt(g) {
		if (busy) return;
		busy = true;
		try {
			await post_json("/lanli/proposals/undo", { group: g.batch });
			notifications.add("Put back.");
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

	/**
	 * Media puts the files back; lanli remembers it was wrong. A batch's
	 * undo is its own op list — the dates come off, and the question can
	 * come back.
	 */
	async function undo(key) {
		const u = undoable[key];
		if (!u || busy) return;
		busy = true;
		try {
			if (u.undo_ops) {
				const done = await run_ops(u.undo_ops, post_json, patch_json);
				if (done.skipped.length) throw new Error(done.skipped[0].said);
			} else {
				if (u.seqs.length) await post_json("/media/tree/undo", { seqs: u.seqs });
				await post_json("/lanli/proposals/undone", { ids: u.ids }).catch(() => {});
			}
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
		<h2 class="notch-clear">Filing</h2>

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
						{#if u.undo_ops}
							Dated {u.dated} — they're on the timeline now.
						{:else}
							Filed {u.filed} — {u.title}.
						{/if}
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
				{#each list as g (g.batch)}
					{@const open = !!expanded[g.batch]}
					{@const hidden = hidden_count(g)}
					{@const receipt = is_receipt(g)}
					{@const lead = lead_of(g)}
					{@const a = answers[g.batch] ?? NO_ANSWER}
					{@const found_when = when_in(a.when)}
					{@const found_place = place_in(a.when, bare_ok(g))}
					{@const named = targets_in(a.when, rows_of(g), found_place ?? a.read)}
					{@const moving = named.length && named.length < rows_of(g).length ? targets_line(named) : "them"}
					{@const sheet = sheet_of(g)}
					{@const names = names_line(g)}
					<div class="entry" class:receipt transition:slide>
						<!-- The head is the decision: what, how many, where it would go,
						     where it came from, and the librarian's one sentence about
						     it — enough to say yes without opening a thing. On a receipt
						     it is the news instead: what went where, Undo or Got it. -->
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
								<div class="title">
									<b>{lead.n} {lead.noun}</b>
									{#if lead.to}
										→ <b>{lead.to}</b>
									{/if}
									{#if lead.from}<span class="detail"> · {lead.from}</span>{/if}
									{#if g.count && g.unsure?.length}
										<span class="detail">
											· and {g.unsure.length} it's not so sure about
										</span>
									{/if}
								</div>
								{#if receipt}
									<div class="what">{g.receipt?.text ?? g.what}</div>
								{:else if g.what}
									<div class="what">{g.what}</div>
								{/if}
								{#if g.why && g.why !== g.what && !is_question(g) && !receipt}
									<div class="detail">{g.why}</div>
								{/if}
							</div>
							<div class="acts">
								{#if receipt}
									{#if g.receipt?.undo}
										<button
											class="quiet"
											disabled={busy}
											title="Put them back where they were"
											on:click={() => undo_receipt(g)}
										>
											Undo
										</button>
									{/if}
									<button disabled={busy} on:click={() => seen(g)}>Got it</button>
								{:else}
									{#if g.count && !is_question(g)}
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
								{/if}
							</div>
						</div>

						<!-- The contact sheet: a glance at what's inside, and the names -->
						{#if sheet.length || names}
							<div class="sheet">
								{#each sheet as r (r.id)}
									<button class="thumb" title={r.name} on:click={() => open_stage(r)}>
										<img
											src={thumb_src(r.media, r.kind)}
											alt=""
											loading="lazy"
											on:error={() => (no_thumb = new Set(no_thumb).add(r.id))}
										/>
									</button>
								{/each}
								{#if names}<span class="names detail">{names}</span>{/if}
							</div>
						{/if}

						{#if g.said}
							<p class="said detail">You said: “{g.said}”</p>
						{/if}

						{#if receipt}
							<!-- Nothing to answer on a receipt: the rows say where each went -->
						{:else if is_yes_no(g)}
							<div class="ask fr fac">
								<span class="question" style="flex-grow:1">{g.question}</span>
								<button disabled={busy} on:click={() => answer_yes(g, true)}>Yes, leave it</button>
								<button class="quiet" disabled={busy} on:click={() => answer_yes(g, false)}>
									No, look closer
								</button>
							</div>
						{:else}
							<!-- One field on every card: the question's answer, a place of
							     your own, or a word back — the line under it says which
							     the page read. -->
							<form class="ask" on:submit|preventDefault={() => answer(g)}>
								{#if is_question(g)}
									<p class="question">
										{g.question}
										{#if g.when_guess}
											<span class="detail">I'd guess {g.when_guess}.</span>
										{/if}
									</p>
								{/if}
								<div class="fields">
									<input
										class="when"
										type="text"
										placeholder={hint_of(g)}
										aria-label="Your answer"
										value={a.when}
										on:input={(e) => typed(g, e.target.value)}
									/>
									<button type="submit" disabled={busy || !a.when.trim()}>
										Save
									</button>
								</div>
								{#if a.when.trim()}
									<p class="detail parsed">
										{#if found_place}
											→ {place_shown(found_place.place)} · Save files {lead.n === "1" ? "it" : moving} there
										{:else if found_when && is_question(g)}
											{found_when.date} · “{without(a.when, found_when.words)}”
										{:else if a.read?.reading}
											Reading… Save now keeps the words as they are.
										{:else if a.read?.place}
											→ {place_shown(a.read.place)} · Save files {lead.n === "1" ? "it" : moving} there
										{:else if a.read?.date && is_question(g)}
											{a.read.date} · “{a.read.note}”
										{:else if a.read?.asked || found_when}
											Save keeps that — I'll think again.
										{:else}
											…
										{/if}
									</p>
								{/if}
							</form>
						{/if}

						{#if open}
							<div class="rows" transition:slide>
								{#if !rows_of(g).length}
									<p class="detail empty">
										I can't list these yet — the file rows come with the
										librarian's next update.
									</p>
								{/if}
								{#each rows_of(g).slice(0, shown[g.batch] ?? PAGE_ROWS) as row (row.id)}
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
													src={thumb_src(row.media, row.kind)}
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
											{#if row.tagged}<p class="caption">{row.tagged}</p>{/if}
											{#if row.heard}<p class="caption heard">“{row.heard}”</p>{/if}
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
								{#if rows_of(g).length > (shown[g.batch] ?? PAGE_ROWS)}
									<button
										class="small show-more"
										on:click={() =>
											(shown = {
												...shown,
												[g.batch]: (shown[g.batch] ?? PAGE_ROWS) + PAGE_ROWS * 2,
											})}
									>
										Show {Math.min(
											PAGE_ROWS * 2,
											rows_of(g).length - (shown[g.batch] ?? PAGE_ROWS),
										)} more of {rows_of(g).length}
									</button>
								{/if}
								{#if hidden}
									<p class="detail more">
										…and {hidden.toLocaleString()} more like these{#if !receipt}
											— {is_question(g) ? "That's when" : "File them"} takes those too{/if}.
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
	/* A receipt is news, not a decision: the same card, a touch quieter */
	.entry.receipt .head {
		background: transparent;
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
	/* The question's form: its own row under the head, the fields wrapping
	   so a phone gets the date on one line and the note on the next. */
	.ask {
		padding: 0.5em 0.7em 0.6em;
		border-top: 1px solid var(--border);
	}
	.question {
		margin: 0 0 0.4em;
		font-weight: bold;
	}
	.question .detail {
		font-weight: normal;
	}
	.fields {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.4em;
	}
	.fields input {
		margin: 0;
	}
	.fields .when {
		width: 100%;
		min-width: 0;
		box-sizing: border-box;
	}
	.title {
		line-height: 1.35;
	}
	.what {
		margin-top: 0.15em;
	}
	/* The sheet: a few thumbs and the names, wrapping on a phone */
	.sheet {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px 10px;
		padding: 0.4em 0.7em;
		border-top: 1px solid var(--border);
	}
	.sheet .thumb {
		width: 56px;
		height: 56px;
		flex: none;
	}
	.sheet .names {
		flex: 1 1 12em;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.said {
		margin: 0;
		padding: 0.3em 0.7em 0;
	}
	.parsed {
		margin: 0.2em 0 0;
	}
	.show-more {
		margin: 0.5em 0 0;
	}
	.fields button {
		margin: 0;
		flex: none;
		white-space: nowrap;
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
	.caption.heard {
		font-style: italic;
		display: -webkit-box;
		-webkit-line-clamp: 3;
		-webkit-box-orient: vertical;
		overflow: hidden;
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
	/* A row's tools: squarer than the page's buttons, an outline, a
	   little presence — and where they were. */
	.small {
		padding: 3px 10px;
		font-size: 0.85em;
		/*border: 1px solid var(--text-muted);*/
		border-radius: 4px;
		background: var(--background-alt);
	}
	.small:hover {
		border-color: var(--text-main);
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
