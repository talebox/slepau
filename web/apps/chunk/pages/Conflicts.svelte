<script>
	/**
	 * Conflicts inbox.
	 *
	 * A conflict copy is a real chunk carrying `conflict_of: <original>`.
	 * Resolving is human: nothing merges itself, ever. What this page owes
	 * the human is the decision, not the diffing — so copies gather under
	 * the note they forked from, one card per note, and the card asks one
	 * question with an answer on it.
	 *
	 * It used to be a row per copy, opening a two-column pair of whole
	 * texts to compare by eye. That is a desktop diff viewer wearing an
	 * inbox's clothes, and it scaled the wrong way: a stale base collects
	 * copies at the rate its owner types, so the day it mattered there
	 * were fourteen of one note and fourteen times the same question. One
	 * column throughout, and what changed rather than what it all says.
	 */
	import { slide } from "svelte/transition";
	import { CHUNK } from "@stores/resources/chunk.ts"
	import { actions, conflicts$, db, editing_id$ } from "../store";
	import PassedSince from "@comps/PassedSince.svelte";
	import Confirm from "@comps/Confirm.svelte";
	import notifications from "@stores/notifications";
	import { report } from "@stores/chrome";
	import { setStatus } from "@stores/status";
	import { in_app, pending$ } from "@stores/bridge";
	import Offline from "@comps/Offline.svelte";
	import { change_line, fold_diff, line_diff } from "./history.js";
	import {
		copies_line,
		copy_title,
		group_copies,
		group_line,
		keep_patch,
	} from "./conflicts.js";

	/** Which note's card is open */
	let open_group = undefined;
	/** Which copy inside it is showing its changes */
	let open_copy = undefined;
	/** The decision waiting on a yes */
	let asking = undefined;
	/** Values fetched to show a diff, by chunk id — the *whole text*, on
	 * purpose: a diff is a repair tool and shows the block too. */
	let values = {};
	/** The views fetched for the same ids — the *fields*: the note's name, and
	 * what a keep writes with. A view has no text and a value has no fields,
	 * so the page holds both and neither stands in for the other. */
	let views = {};
	/** A card mid-write, so its buttons can't be pressed twice */
	let working = undefined;

	/** **Conflicts are server-side by design** (`docs/offline.md`, "What still
	 *  needs a box"): the box recognises a copy and lists it in
	 *  `views/conflicts`, and the mirror never invents one. Fetched online the
	 *  view is cached and answers last-known, so an answered inbox keeps its
	 *  rows however stale; a device that never visited it waits on nobody, and
	 *  "Asking the server…" for ever reads as a page still loading. One
	 *  sentence for that, on the state the machine has already declared. */
	$: offline = in_app && $pending$?.state === "offline";

	$: groups = group_copies($conflicts$);

	function toggle_group(group) {
		open_group = open_group === group.key ? undefined : group.key;
		open_copy = undefined;
		// The note itself, once — it names the card and every diff under it
		if (open_group) {
			value_of(group.original);
			view_of(group.original);
		}
	}

	/**
	 * A value, once. Reads go through the socket like everything else, so
	 * this is also what the app's cache learns the note from — which is
	 * what the next write's base is made of.
	 */
	function value_of(id) {
		if (!id) return Promise.resolve(undefined);
		if (values[id] !== undefined) return Promise.resolve(values[id]);
		return db.send_promise({ resource: CHUNK.value(id) }).then(
			([v]) => {
				values = { ...values, [id]: v };
				return v;
			},
			() => undefined,
		);
	}

	/**
	 * The note as a *field client* sees it, once: `props.title`, the whole
	 * `body`, and the `value_hash` a patch is measured against. This is the
	 * only read `keep` needs — it never assembles a value, and the block it
	 * never held is the server's to keep (`docs/notes.md`).
	 */
	function view_of(id) {
		if (!id) return Promise.resolve(undefined);
		if (views[id] !== undefined) return Promise.resolve(views[id]);
		return db.send_promise({ resource: CHUNK.note(id) }).then(
			([v]) => {
				views = { ...views, [id]: v };
				return v;
			},
			() => undefined,
		);
	}

	function show_copy(group, copy) {
		open_copy = open_copy === copy.id ? undefined : copy.id;
		if (open_copy) {
			value_of(copy.id);
			value_of(group.original);
			view_of(copy.id);
			view_of(group.original);
		}
	}

	/**
	 * **The verb the inbox was missing.** One copy's fields go back onto the
	 * note as a patch — a new version through the ordinary edit door, never a
	 * rewrite — and the pile that came with it goes to the trash, where Undo
	 * can still reach all of it.
	 *
	 * The patch names the base it was read at (`value_hash`), so a keep races
	 * exactly like any other edit: if the note moved since, the keep is a
	 * conflict copy of its own rather than a silent overwrite.
	 */
	function keep(group, copy) {
		working = group.key;
		Promise.all([view_of(copy.id), view_of(group.original)])
			.then(([copy_view, original_view]) => {
				const patch = keep_patch(copy_view, original_view);
				if (!patch) {
					return Promise.reject(
						"Couldn't read both versions — open the copy and copy its text out.",
					);
				}
				return setStatus(
					report(
						db.send_promise({
							resource: CHUNK.patch(group.original),
							value: JSON.stringify(patch),
						}),
					),
				).then(() => discard(group));
			})
			.then(
				() => notifications.add("Kept. The copies are in the trash."),
				(err) => notifications.addError(String(err ?? "Couldn't keep that one.")),
			)
			.finally(() => (working = undefined));
	}

	/** Every copy in the pile to the trash; the note itself stays as it is */
	function discard(group) {
		return actions.chunks.del(group.copies.map((c) => c.id)).then(() => {
			open_group = undefined;
			open_copy = undefined;
			db.maybe_request_views();
		});
	}

	function discard_only(id) {
		return actions.chunks.del([id]).then(() => {
			if (open_copy === id) open_copy = undefined;
			db.maybe_request_views();
		});
	}

	function copy_text(v) {
		navigator.clipboard.writeText(v ?? "").then(
			() => notifications.add("The copy's text is in your clipboard."),
			() => notifications.addError("Couldn't copy, select it by hand."),
		);
	}

	/**
	 * What the card calls the note. The note's own title once we've read its
	 * view — but the copies carry one too, and that one costs no round trip,
	 * so a card is never nameless while it waits.
	 */
	const card_name = (group) =>
		views[group.original]?.props?.title ||
		copy_title(group.newest?.props?.title) ||
		group.original ||
		"a note";

	function answer(yes) {
		const it = asking;
		asking = undefined;
		if (!yes || !it) return;
		if (it.what === "keep") keep(it.group, it.copy);
		else if (it.what === "discard") discard(it.group);
		else if (it.what === "one") discard_only(it.id);
	}
</script>

<!-- The page pads the serration and says how far in it stands; the heading is
     the one line that would hit the corner (docs/ui/chrome.md). -->
<div class="conflicts page serration-pad">
	<h2 class="notch-clear">
		Conflicts {groups.length ? `(${$conflicts$?.length ?? 0})` : ""}
	</h2>

	{#if !$conflicts$ && offline}
		<Offline />
	{:else if !$conflicts$}
		<p class="detail">Asking the server…</p>
	{:else if !groups.length}
		<div class="tip fc">
			<span>Nothing to resolve 🎉</span>
			<span class="detail">
				A copy shows up here when an edit made offline met a newer note at
				home.
			</span>
		</div>
	{:else}
		<!-- `out:slide|local`, for the trash's two reasons (`Trash.svelte`): the
		     cards land *after* the page is on screen (`views/conflicts` arrives over
		     the socket), so a bidirectional slide unfolded the whole inbox on every
		     visit — and a plain `out:` would slide the pile out over the page already
		     mounting beside it, because Svelte holds this page's DOM until its outros
		     finish. A pile the reader resolves is the block's own leaving, so that
		     one still slides. The two panels a card opens below are the reader's own
		     clicks: they keep their `transition:`, with `|local` so an open panel
		     does not hold this page either. -->
		{#each groups as group (group.key)}
			{@const busy = working === group.key}
			<div class="entry" out:slide|local>
				<button class="head fr fac" on:click={() => toggle_group(group)}>
					<span class="name">{card_name(group)}</span>
					<span class="detail">{copies_line(group.copies.length)}</span>
					<span class="detail"><PassedSince epoch_seconds={group.at} /></span>
				</button>

				<!-- The decision, on the card. A pile is one question, and the
				     newest copy is almost always the answer to it. -->
				<div class="decide fr fac">
					<button
						class="keep"
						disabled={busy || !group.original}
						on:click={() =>
							(asking = { what: "keep", group, copy: group.newest })}
					>
						Keep the newest
					</button>
					<button
						disabled={busy}
						on:click={() => (asking = { what: "discard", group })}
					>
						Keep the note as it is
					</button>
					{#if group.original}
						<button class="plain" on:click={() => ($editing_id$ = group.original)}>
							Open the note
						</button>
					{/if}
				</div>

				{#if open_group === group.key}
					<div class="copies" transition:slide|local>
						<p class="detail">{group_line(group.copies.length)}</p>
						{#each group.copies as c (c.id)}
							<div class="copy">
								<button class="copy-head fr fac" on:click={() => show_copy(group, c)}>
									<span class="name">{copy_title(c.props?.title) || c.id}</span>
									<span class="detail"><PassedSince epoch_seconds={c.modified} /></span>
								</button>

								{#if open_copy === c.id}
									<div class="panel" transition:slide|local>
										{#if values[c.id] === undefined || (group.original && values[group.original] === undefined)}
											<p class="detail">Reading…</p>
										{:else}
											{@const full = line_diff(values[group.original], values[c.id])}
											{@const diff = fold_diff(full)}
											<p class="detail">
												What this copy would change · {change_line(full)}
											</p>
											{#if diff.length}
												<pre class="diff">{#each diff as [op, line]}{#if op === "…"}<span class="fold">… {line} unchanged {line === 1 ? "line" : "lines"}</span>{:else}<span class:came={op === "+"} class:gone={op === "-"}>{op === " " ? "  " : `${op} `}{line}</span>{/if}{"\n"}{/each}</pre>
											{/if}
										{/if}
										<div class="actions fr">
											<button
												class="keep"
												disabled={busy || !group.original}
												on:click={() => (asking = { what: "keep", group, copy: c })}
											>
												Keep this one
											</button>
											<button on:click={() => copy_text(values[c.id])}>
												Copy its text
											</button>
											<button
												class="bad"
												on:click={() => (asking = { what: "one", id: c.id })}
											>
												Delete this copy
											</button>
										</div>
									</div>
								{/if}
							</div>
						{/each}
					</div>
				{/if}
			</div>
		{/each}
	{/if}
</div>

{#if asking}
	<Confirm inverted action={answer}>
		{#if asking.what === "keep"}
			Put this copy's words on the note? The {copies_line(
				asking.group.copies.length,
			)} go to the trash — Undo brings them back.
		{:else if asking.what === "discard"}
			The note stays exactly as it is and the {copies_line(
				asking.group.copies.length,
			)} go to the trash. Undo brings them back.
		{:else}
			Delete this conflict copy? The note stays exactly as it is.
		{/if}
	</Confirm>
{/if}

<slot />

<style>
	.conflicts {
		/* Not the `padding` shorthand: it would out-specify .serration-pad's
		   padding-top. The two vars are this box's half of the discipline — its
		   own gap under the serration, and how far in it already stands. */
		padding-inline: 1em;
		padding-bottom: 40vh;
		--serration-gap: 1em;
		/* A centred column does not stand at the viewport's edge, so the notch
		   owes only the remainder (`pages/Trash.svelte` says it in full). */
		--notch-inset: calc(max(0px, (100vw - 800px) / 2) + 1em);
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
	.head {
		width: 100%;
		margin: 0;
		gap: 0.7em;
		border-radius: 0;
		background: var(--background-alt);
	}
	/* The name takes the room; the two counts keep their own width so a
	   long heading never pushes them off a narrow screen. */
	.name {
		flex-grow: 1;
		text-align: left;
		overflow-wrap: anywhere;
	}
	.decide {
		flex-wrap: wrap;
		gap: 0.5em;
		padding: 0.6em 0.8em;
	}
	.decide button,
	.actions button {
		margin: 0;
	}
	.keep {
		font-weight: 600;
	}
	.plain {
		opacity: 0.8;
	}
	.copies {
		padding: 0 0.8em 0.8em;
	}
	.copy {
		border-top: 1px solid var(--border);
	}
	.copy-head {
		width: 100%;
		margin: 0;
		gap: 0.7em;
		border-radius: 0;
		background: none;
	}
	.panel {
		padding-bottom: 0.6em;
	}
	/* Wide content scrolls inside its own box — the page never does */
	.diff {
		max-height: 40vh;
		overflow: auto;
		white-space: pre;
		margin: 0 0 0.5em 0;
		font-size: 0.9em;
	}
	.came {
		color: var(--tone-ok, #39a33c);
	}
	.gone {
		color: #b93737;
		opacity: 0.85;
	}
	.fold {
		opacity: 0.6;
	}
	.actions {
		flex-wrap: wrap;
		gap: 0.5em;
	}
	.bad {
		color: #b93737;
	}
</style>
