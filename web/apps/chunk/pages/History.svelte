<script>
	/**
	 * A note's steps back — `/history/:id`, the editor's history door.
	 *
	 * The socket's `chunks/<id>/history` lists them newest first: each is
	 * the note *as it was* before a write replaced it, with who wrote over
	 * it and when. A step opens to what that write changed (its text against
	 * the next-newer one — `GET /chunk/history/{id}/{n}`, fetched on open,
	 * never all at once), and "Restore this" makes the step's text the
	 * note's newest version through the ordinary edit door
	 * (`POST /chunk/history/{id}/{n}`), so the value it replaces is itself
	 * the next step back — undo an undo and you're where you were.
	 *
	 * A deleted note's history still answers to whoever could read it: its
	 * step 0 is the delete, and restoring that is how it comes back under
	 * the same id. The window (`db::history`'s two knobs) is said once, at
	 * the top.
	 *
	 * **Two doors, one listing.** `/history/:id` is a screen of its own — the
	 * trash links to it for a note whose editor is not open
	 * (`pages/Trash.svelte`) — and the editor opens this same component in the
	 * house dialog (`pages/Edit.svelte`'s `open_history`: a left plate on a
	 * desk, the screen on a finger). That is `embedded`: the panel draws no
	 * arrow of its own (its own ×, or the plate's wash, puts it away —
	 * `on_close`), "Open the note" is not offered (you never
	 * left it), and the page's own bottom air, serration pad and notch
	 * arithmetic give way to the plate's (the `.history.embedded` rules below),
	 * which already pads — so on a desk the guest adds none of its own, and on
	 * a finger, where the surface *is* the screen, it owes the phone's insets.
	 */
	import { slide } from "svelte/transition";
	import { actions, db, editing_id$ } from "../store";
	import { fetchE, is_offline } from "@utils/network";
	import Offline from "@comps/Offline.svelte";
	import { bytes_to_pretty } from "@utils/utils";
	import notifications from "@stores/notifications";
	import PassedSince from "@comps/PassedSince.svelte";
	import {
		WINDOW_LINE,
		change_line,
		changer,
		fold_diff,
		line_diff,
		newer_of,
		quoted,
		rekeyed,
		same_step,
		step_line,
	} from "./history.js";

	export let id;
	/**
	 * Is this the editor's panel rather than the `/history/:id` screen? Two
	 * differences are in the markup: the arrow and "Open the note" are the
	 * *route's* (only a route has somewhere to go back to, or a note to open),
	 * so both are gone here — the editor's own X, or its wash, is the way out.
	 * A third is in the styles below: the plate is not the page, so it wears
	 * the `.history.embedded` variant instead of the page's bottom air,
	 * serration pad and notch arithmetic.
	 */
	export let embedded = false;
	/** **The way out, when this is a panel and not a page.** The editor's own X
	 *  cannot stand over the house dialog (`Modal` is in the browser's top
	 *  layer — `pages/Edit.svelte`'s comment says why), so an embedded listing
	 *  draws its own × in the corner that X used to own. Omitted on the
	 *  `/history/:id` page, whose way out is the arrow and the browser's back. */
	export let on_close = undefined;

	const user$ = db.subscribeToUser();
	$: me = $user$?.user;

	// The steps: the first list over HTTP (`GET /chunk/history/{id}`), so
	// "no history" is an answer — a subscription's own request is
	// fire-and-forget and a refusal would leave the page asking forever,
	// while a reply-id'd ask paints the status red for a note that merely
	// hasn't been edited. Then live over the socket: `store.js` re-asks
	// `chunks/<id>/history` on every broadcast of the note's view, so a
	// write from anywhere is a new row here.
	let steps, none, problem;
	/** The listing can't be read because there is no box: one sentence, not
	 * the wire's status, and no "Asking the server…" left waiting. */
	let offline = false;
	let open = {};
	/** One step's text, by `n`, once fetched */
	let values = {};
	$: if (id) {
		steps = undefined;
		none = false;
		problem = undefined;
		offline = false;
		open = {};
		values = {};
		ask(id);
	}
	async function ask(id_) {
		try {
			const rows = await fetchE(`/chunk/history/${id_}`).then((r) => r.json());
			if (id_ === id && steps === undefined) steps = Array.isArray(rows) ? rows : [];
		} catch (e) {
			if (id_ !== id) return;
			if (/NotFound/.test(String(e ?? ""))) none = true;
			else if (is_offline(e)) offline = true;
			else problem = e;
		}
	}
	$: steps$ = id ? db.subscribeTo(`chunks/${id}/history`, { request_on: false }) : undefined;
	$: if (Array.isArray($steps$)) take($steps$);
	$: if (none && !steps) steps = [];
	/**
	 * A fresh listing. Steps are numbered from the newest, so a write that
	 * landed since renumbers every one of them: a text fetched under the old
	 * numbers would show under another step's label, with "Restore this"
	 * aimed at that other step. What no longer names the same step is
	 * dropped, and the panel with it (`rekeyed`).
	 */
	function take(rows) {
		values = rekeyed(values, steps, rows);
		open = rekeyed(open, steps, rows);
		steps = rows;
	}
	/** The row now listed under `n`, if any */
	const at_n = (n) => steps?.find((s) => s.n === n);

	// The live note — step 0 is diffed against it — and whether there is one
	$: value$ = id ? db.subscribeTo(`chunks/${id}/value`) : undefined;
	$: live = value$ && typeof $value$ === "string" ? $value$ : undefined;
	const trash$ = db.subscribeTo("views/trash");
	$: deleted = Array.isArray($trash$) && $trash$.some((r) => r?.id === id);

	// The note's own title is a field the view carries, never line 1 read out
	// of a text (`docs/notes.md`). The listing is the fallback: its step 0 is
	// the version *before* the newest write, so it can trail a rename.
	$: view$ = id ? db.subscribeTo(`chunks/${id}`) : undefined;
	$: name = (view$ && $view$?.props?.title) || steps?.[0]?.title;

	/**
	 * One step's text, once — `GET /chunk/history/{id}/{n}`. Kept only if
	 * `n` still names the step asked for by the time it answers: a write
	 * that landed meanwhile moved the numbers, and the text is another
	 * step's now.
	 */
	async function load(s) {
		const n = s.n;
		if (typeof values[n] === "string") return values[n];
		const text = await fetchE(`/chunk/history/${id}/${n}`).then((r) => r.json());
		if (!same_step(at_n(n), s)) return undefined;
		values[n] = typeof text === "string" ? text : String(text ?? "");
		return values[n];
	}
	/** Open a step to what its write changed: its text, and the one after */
	async function toggle(s) {
		const n = s.n;
		if (open[n]) {
			open[n] = false;
			return;
		}
		open[n] = true;
		try {
			await load(s);
			const newer = at_n(n - 1);
			if (newer) await load(newer);
		} catch (e) {
			if (!is_offline(e))
				notifications.addError(`Couldn't read that version — ${e}`);
			open[n] = false;
		}
	}

	let busy = false;
	async function restore(s) {
		if (busy) return;
		busy = true;
		try {
			await actions.chunks.restore(id, s.n);
			notifications.add(
				deleted && s.n === 0 ? `${quoted({ id, title: name })} is back.` : "Restored — that's the note now.",
			);
			open = {};
			values = {};
			db.maybe_request_update(`chunks/${id}/history`);
			db.maybe_request_update(`chunks/${id}/value`);
		} catch (e) {
			// **Offline, a restore is a refusal, not a status** (the trash's own
			// branch): the wire's `503 Couldn't reach your family's boxes: …` names
			// a code nobody can act on, so the sentence names the box instead. A
			// box that answered "no" still says why.
			notifications.addError(
				is_offline(e)
					? "Couldn't restore — the box isn't here."
					: `Couldn't restore — ${e}`,
			);
		}
		busy = false;
	}
	const size = (bytes) => bytes_to_pretty(bytes) ?? `${bytes ?? 0} B`;
</script>

<!-- The page pads the serration and says how far in it stands; the head row
     is the one line that would hit the corner (docs/ui/chrome.md). The
     editor's panel is not the page: `.embedded` hands both to the plate
     (`Modal` pads), and keeps only the room for its own ×, which is the way
     out when no page stands under it. -->
<div class="history page serration-pad" class:embedded>
	<div class="head fr fac notch-clear">
		{#if !embedded}
			<button class="back" title="Back" on:click={() => history.back()}>
				<svg fill="currentColor" viewBox="0 0 16 16">
					<path
						fill-rule="evenodd"
						d="M11.354 1.646a.5.5 0 0 1 0 .708L5.707 8l5.647 5.646a.5.5 0 0 1-.708.708l-6-6a.5.5 0 0 1 0-.708l6-6a.5.5 0 0 1 .708 0z"
					/>
				</svg>
			</button>
		{/if}
		<h2>History <span class="detail">{name ?? id}</span></h2>
		<div style="flex-grow:1" />
		{#if !deleted && !embedded}
			<button class="quiet" on:click={() => ($editing_id$ = id)}>Open the note</button>
		{/if}
		{#if embedded && on_close}
			<button class="quiet" title="Close" aria-label="Close" on:click={on_close}
				>×</button
			>
		{/if}
	</div>
	<p class="detail">
		{WINDOW_LINE}
		{#if deleted}This note is in the trash — restoring a version brings it back.{/if}
	</p>

	{#if offline}
		<Offline />
	{:else if problem}
		<p class="detail">Couldn't load the history — {problem}.</p>
	{:else if !steps}
		<p class="detail">Asking the server…</p>
	{:else if !steps.length}
		<div class="tip fc">
			<span>No steps back yet — nothing's replaced this note lately.</span>
		</div>
	{:else}
		{#each steps as s (s.n)}
			<!-- `out:slide|local` for the same two reasons as the trash's rows
			     (`Trash.svelte`): the listing lands after the page does, so a
			     bidirectional slide unfolded the page on arrival — and a plain
			     `out:` would slide every step out while the *next* page is already
			     being mounted beside it, because Svelte holds this page's DOM until
			     its outros finish. The modifier keeps the slide for the block that
			     is really leaving (a step the listing dropped) and none for the
			     page's teardown. The panel below keeps its `transition:` — opening
			     a step is the reader's own click. -->
			<div class="step" out:slide|local>
				<div class="row fr fac">
					<button class="lead" aria-expanded={!!open[s.n]} on:click={() => toggle(s)}>
						<span class="chevron">{open[s.n] ? "▾" : "▸"}</span>
						<span>{step_line(s, me, deleted)}</span>
						<span class="detail"><PassedSince epoch_seconds={s.at} /> ago</span>
						{#if s.title && s.title !== name}
							<span class="detail">“{s.title}”</span>
						{/if}
						<span class="detail">{size(s.bytes)}</span>
					</button>
					<button
						class="restore"
						disabled={busy}
						title="Make this the note's newest version"
						on:click={() => restore(s)}
					>
						Restore this
					</button>
				</div>
				{#if open[s.n]}
					{@const before = values[s.n]}
					{@const after = newer_of(s.n, values, live, deleted)}
					<!-- **`|local` on a panel too**, and the modifier is the same
					     sentence as the rows': the panel is *this block's*, so the
					     reader's own click still slides it open and shut — and if a
					     step is open when the page is left, the page goes in the same
					     tick instead of holding its DOM until the panel finishes. Under
					     the build's Svelte (3.59.2) the *intro* is unaffected
					     (`i(local)` runs either way), which is what a click wants. -->
					<div class="panel" transition:slide|local>
						{#if before === undefined || after === undefined}
							<p class="detail">Reading…</p>
						{:else if after === null}
							<!-- The delete: nothing after it, so the text itself is the preview -->
							<pre class="text">{before}</pre>
						{:else}
							{@const full = line_diff(before, after)}
							{@const diff = fold_diff(full)}
							<p class="detail">What {changer(s, me)} changed · {change_line(full)}</p>
							{#if diff.length}
								<pre class="diff">{#each diff as [op, line]}{#if op === "…"}<span class="fold">… {line} unchanged {line === 1 ? "line" : "lines"}</span>{:else}<span class:came={op === "+"} class:gone={op === "-"}>{op === " " ? "  " : `${op} `}{line}</span>{/if}{"\n"}{/each}</pre>
							{/if}
						{/if}
					</div>
				{/if}
			</div>
		{/each}
	{/if}
</div>

<slot />

<style>
	.history {
		padding-inline: 1em;
		padding-bottom: 40vh;
		--serration-gap: 1em;
		/* The same arithmetic as the trash's page: a centred column is not at
		   the viewport's edge, so the notch owes only the remainder
		   (`pages/Trash.svelte` says it in full). */
		--notch-inset: calc(max(0px, (100vw - 800px) / 2) + 1em);
		max-width: 48rem;
	}
	/* **The editor's panel is not the page.** `padding-bottom: 40vh` is room
	   for the *island's* chrome as a page scrolls past; a floating plate
	   never scrolls past anything, so it is 40vh of dead space at its foot.
	   And the plate stands off the screen's own edges, so the notch's
	   `100vw` arithmetic — how far a centred column already leans in from the
	   edge the gear owns — measures an edge this is not at: the plate cancels
	   the indent instead. The surface the plate's guest scrolls *is* this
	   element (`Modal`'s `full` is `overflow: hidden`), so the listing owns
	   its own scroller here. */
	.history.embedded {
		max-width: none;
		/* **The plate already pads** (`Modal`'s dialogue carries `padding: 2em`),
		   so the guest adds none of its own on a desk; a guest that pads again
		   doubles every margin (owner, 2026-10-08: *its container is really
		   chunky … both the popup's padding and its own*). The serration pad gives
		   way with it: a floating plate is not under the serration. */
		padding-top: 0;
		padding-inline: 0;
		padding-bottom: 0;
		--notch-inset: 100vw;
		height: 100%;
		box-sizing: border-box;
		overflow-y: auto;
		overscroll-behavior: contain;
		/* The ground the rows stand on: the listing declares it, so a pose
		   that hands it the whole screen (`Modal`'s `full`) cannot leave the
		   alt rows on the alt ground the dialog defaults to. */
		background: var(--background-body);
	}
	/* …but on a finger the panel **is** the screen (`Modal`'s `full`): edge to
	   edge, so the page's own notch arithmetic is right again and the notch
	   itself is real — the sheet owes the safe areas its own padding
	   (`Emojis.svelte`'s `.picker` is the same sentence). */
	@media (pointer: coarse) {
		.history.embedded {
			--notch-inset: calc(max(0px, (100vw - 800px) / 2) + 1em);
			padding: calc(env(safe-area-inset-top, 0px) + 0.5em) 1em
				calc(env(safe-area-inset-bottom, 0px) + 1em);
		}
	}
	.head {
		gap: 0.5em;
		margin-bottom: 0.5em;
	}
	.head h2 {
		margin: 0;
	}
	.head .detail {
		overflow-wrap: anywhere;
	}
	.back {
		margin: 0;
		padding: 0.3em;
		width: 2em;
		height: 2em;
		background: none;
	}
	.detail {
		opacity: 0.7;
		font-size: 0.85em;
		font-weight: normal;
	}
	.quiet {
		opacity: 0.75;
		margin: 0;
	}
	/* The step cards: one border, one round, one rhythm — the row is the
	   handle and the panel the reveal. */
	.step {
		border: 1px solid var(--border);
		border-radius: 12px;
		margin-block: 0.7em;
		overflow: hidden;
	}
	.row {
		gap: 0.5em;
		padding: 0.4em 0.7em 0.4em 0.45em;
		background: var(--background-alt);
	}
	.row button {
		margin: 0;
	}
	/* The one action the row offers, kept a quiet bordered word beside the
	   sentence: the house's own `.quiet` shape, not a second primary. */
	.restore {
		flex: none;
		padding: 0.35em 0.8em;
		border: 1px solid var(--border);
		border-radius: 8px;
		background: none;
		color: var(--text-muted);
		font-size: 0.9em;
		cursor: pointer;
	}
	.restore:hover {
		color: var(--text-bright);
	}
	.restore:disabled {
		opacity: 0.5;
		cursor: default;
	}
	/* The sentence is the handle: it opens the step, and doesn't look like a
	   form control */
	.lead {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5em;
		background: none;
		border: none;
		padding: 0.2em 0.3em;
		font-size: inherit;
		text-align: left;
		cursor: pointer;
	}
	.chevron {
		width: 1.2em;
		text-align: center;
		color: var(--text-muted);
	}
	.panel {
		padding: 0.6em 0.7em 0.8em;
		border-top: 1px solid var(--border);
	}
	.panel p {
		margin: 0 0 0.5em;
	}
	pre {
		margin: 0;
		padding: 0.6em 0.7em;
		border-radius: 8px;
		background: var(--background);
		max-height: 50vh;
		overflow: auto;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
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
</style>
