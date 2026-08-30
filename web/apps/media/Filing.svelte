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
	 */
	import { onMount } from "svelte";
	import { slide } from "svelte/transition";
	import { fetchE, fetchJson } from "@utils/network";
	import notifications from "@stores/notifications";
	import { open_count, group_title, run_ops } from "./filing";

	/** The groups, `undefined` while asking, `null` when nobody answered. */
	let groups = undefined;
	let busy = false;
	/** Which group's tail is open. */
	let expanded = {};
	/** One-tap undo for what was just filed: key → {title, filed, seqs, ids}. */
	let undoable = {};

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

	$: list = Array.isArray(groups) ? groups : [];
	$: waiting = open_count(list);
</script>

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
					<span>Nothing waiting 🎉</span>
					<span class="detail">
						The librarian files what it's sure of and asks you about the
						rest — suggestions land here.
					</span>
				</div>
			{/if}
		{:else}
			<p class="detail">
				Nothing has moved — you decide. Filed things get one tap of Undo.
			</p>

			{#each list as g (g.batch)}
				<div class="entry" transition:slide>
					{#if g.count}
						<div class="head fr fac">
							<span style="flex-grow:1">
								{g.count.toLocaleString()}
								{g.count === 1 ? "file" : "files"} → <b>{group_title(g)}</b>
								{#if g.why}<span class="detail"> · {g.why}</span>{/if}
							</span>
							<button
								disabled={busy}
								on:click={() =>
									accept(g.batch, group_title(g), { batch: g.batch })}
							>
								File them
							</button>
							<button
								class="quiet"
								disabled={busy}
								on:click={() => dismiss({ batch: g.batch })}
							>
								Leave them
							</button>
						</div>
					{/if}

					{#if g.unsure?.length}
						<button
							class="tail-toggle"
							on:click={() =>
								(expanded = { ...expanded, [g.batch]: !expanded[g.batch] })}
						>
							{g.count ? "…and" : ""}
							{g.unsure.length} it's not so sure about
							{expanded[g.batch] ? "▾" : "▸"}
						</button>
						{#if expanded[g.batch]}
							<div class="tail" transition:slide>
								{#each g.unsure as row (row.id)}
									<div class="row">
										<div class="paths">
											<span class="detail">{row.from}</span>
											<span>→ {row.to}</span>
											{#if row.why}<span class="why">{row.why}</span>{/if}
										</div>
										<div class="row-actions fr">
											<button
												disabled={busy}
												on:click={() =>
													accept(row.id, row.to, { ids: [row.id] })}
											>
												File it
											</button>
											<button
												class="quiet"
												disabled={busy}
												on:click={() => dismiss({ ids: [row.id] })}
											>
												Leave it
											</button>
										</div>
									</div>
								{/each}
							</div>
						{/if}
					{/if}
				</div>
			{/each}
		{/if}
	{/if}
</div>

<style>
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
		gap: 0.7em;
		padding: 0.6em 1em;
		background: var(--background-alt);
	}
	.head button,
	.row-actions button,
	.entry.done button {
		margin: 0;
		flex: none;
	}
	.quiet {
		opacity: 0.75;
	}
	.tail-toggle {
		display: block;
		width: 100%;
		margin: 0;
		border-radius: 0;
		text-align: left;
		background: none;
		font-size: 0.9em;
		opacity: 0.85;
	}
	.tail {
		padding: 0 1em 0.7em;
	}
	.row {
		display: flex;
		align-items: center;
		gap: 0.7em;
		padding: 0.5em 0;
		border-top: 1px solid var(--border);
	}
	.paths {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
		overflow-wrap: anywhere;
	}
	.why {
		font-style: italic;
		opacity: 0.8;
		font-size: 0.85em;
	}
	.row-actions {
		gap: 0.5em;
	}
</style>
