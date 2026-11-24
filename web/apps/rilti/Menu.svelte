<script>
	/**
	 * **A row's `⋯` — one menu, two poses** (`docs/ui/rilti.md` §3.7): anchored
	 * at the press on a desk (`--z-menu`, the house's menu grammar), a sheet
	 * from the bottom on a hand (`--z-sheet`, the thumb's own half of the
	 * glass). The owner's F4/F7: a row has exactly one action today, and *add
	 * to a list* has no home — this is the home every other verb grows into.
	 *
	 * **Two steps, one surface**: the rows, then — *Add to a list…* — the
	 * picker (`Picker.svelte`), because a press that asks a question is still
	 * the same press. On a desk that second step is the house's `Modal`: a menu
	 * cannot nest a second decision (`docs/ui/chrome.md` §The ladder); on a
	 * hand the sheet grows the question in place.
	 *
	 * **What is not drawn**: *Go to the album* is absent while the press is
	 * already on that album's page (`subject.go` is only handed in by the rail,
	 * §3.7). **`Play next`** is drawn for a record and only for a record (§4.3):
	 * it is disabled — with §3.7's sentence — while nothing is on the bar, and it
	 * queues the record the hand pressed into `@stores/queue`'s tail (`after`, §7
	 * C12), never a second album. While a screen is attached the hand's queue is
	 * not the bar (§7.2), so there is nothing a tail could ride behind and the
	 * row is disabled with the same honest sentence.
	 *
	 * Escape closes the top step only, a press outside closes the surface, and
	 * nothing here plays: the picker and the menu are inert (`§2.4`).
	 */
	import { onDestroy, onMount, tick } from "svelte";
	import Modal from "@comps/Modal.svelte";
	import { attached$, play_next, queue$ } from "@stores/queue";
	import { DISC_HOLE, DISC_OUT, PLAY, PLUS } from "@comps/marks.js";
	import Picker from "./Picker.svelte";
	import { picker_said, subject_said } from "./menu.js";

	/** what the press is about (`menu.js::track_subject` / `album_subject`) */
	export let subject;
	/** the page's playlist store (`lists.js`) — the picker's rows and its one
	 *  write */
	export let store;
	/** the shelf's rows — the picker resolves a list's ids against them, so its
	 *  rows can say how long a list runs (`Picker.svelte`, §3.8) */
	export let rows = [];
	/** **A caller's own rows** — a list row's `⋯` is this same surface with
	 *  *Rename…* and nothing that asks a second question (`Lists.svelte`), so the
	 *  menu's grammar is one component's at every press, not a second copy of
	 *  the ladder's plane. */
	export let acts = null;
	/** the rows this surface is drawing — the subject's, or the caller's */
	let menu_rows = [];
	/** the `⋯` that was pressed, in viewport coords — the desk's pose is
	 *  anchored at the press (`§3.7`); a hand's ignores it */
	export let anchor = null;
	/** the surface closed: the page takes it out of its own markup */
	export let on_close = () => {};

	/** **A hand gets the sheet, a desk the menu** — the pointer's own question
	 *  (`apps/chunk/store.js`'s `is_touch$`, the owner's 2026-10-06 ruling: how
	 *  a hand lands, not how wide the window is). Read once, at mount: a menu
	 *  does not re-pose under the finger that opened it. */
	const pointer_is_a_hand = () =>
		typeof matchMedia === "function" && matchMedia("(pointer: coarse)").matches;
	export let pose = pointer_is_a_hand() ? "sheet" : "menu";

	/** `actions` — the menu's own rows; `picker` — *which list?* A row opens the
	 *  first, an album's `＋ Add to a list` the second (`Index.svelte`). */
	export let step = "actions";
	/** **Was the surface opened on the question itself?** An album's `＋ Add to a
	 *  list` has no menu step behind it (`§3.8`), so Escape there closes the
	 *  surface; a row's `⋯` goes back to its own rows (`§3.7`). */
	const at_picker = step === "picker";

	/** Where the desk's menu stands: below the press, its right edges flush,
	 *  and never off the screen (`§3.7`'s anchored menu). */
	let where = { left: 8, top: 8 };
	let surface = null;
	/** **What had the focus before the surface opened** — a `⋯` on a row, which
	 *  is where the focus goes back when the surface closes (`§3.7`/§3.10: a
	 *  keyboard traversal that ends on `<body>` is a hand that has to find its
	 *  place again). */
	let was_focused = typeof document === "undefined" ? null : document.activeElement;

	/** **The surface takes the focus, and Tab stays inside it** (`§3.7`, §3.10):
	 *  a menu that leaves the focus on the page behind is a dialog that does not
	 *  exist to a keyboard. The first focusable is the first row, or the field
	 *  the picker opened (`Picker.svelte` focuses that itself — this only steps in
	 *  when the focus is not already in the surface). */
	async function hold_focus() {
		await tick();
		if (!surface || surface.contains(document.activeElement)) return;
		surface.querySelector("button, input, [href]")?.focus();
	}
	const focusables = () =>
		surface
			? [...surface.querySelectorAll("button:not(:disabled), input, [href], [tabindex]:not([tabindex='-1'])")]
					.filter((el) => el.offsetParent !== null)
			: [];
	function trap(e) {
		if (e.key !== "Tab") return;
		const items = focusables();
		if (!items.length) return;
		const [first, last] = [items[0], items[items.length - 1]];
		const here = document.activeElement;
		if (e.shiftKey && (here === first || !surface.contains(here))) {
			e.preventDefault();
			last.focus();
		} else if (!e.shiftKey && here === last) {
			e.preventDefault();
			first.focus();
		}
	}

	onMount(async () => {
		if (pose !== "menu" || !anchor?.getBoundingClientRect) return;
		const press = anchor.getBoundingClientRect();
		await tick();
		const box = surface?.getBoundingClientRect();
		const wide = box?.width ?? 224;
		const tall = box?.height ?? 160;
		where = {
			left: Math.max(8, Math.min(press.right - wide, innerWidth - wide - 8)),
			top: Math.max(8, Math.min(press.bottom + 6, innerHeight - tall - 8)),
		};
	});
	/** …and the same when the surface changes step: *Add to a list…* takes the
	 *  rows away and the question takes their place, so the focus follows the
	 *  surface instead of falling to `<body>` with the pressed row. */
	$: if (surface && step) hold_focus();

	/** …and the open press gets the focus back, if it is still a place. */
	onDestroy(() => {
		if (was_focused?.isConnected) was_focused.focus?.();
	});

	/** **Nothing is on this phone** — §3.7's own words for *Play next* with no
	 *  queue: the row is disabled with this title, never hidden (a menu with a
	 *  verb that vanishes reads as a menu that lost something). */
	const NOTHING_ON = "Nothing is on this phone. Play the album to start from here.";
	/** …**and the music is on a screen, not nowhere** (§3.7, §4.3, audit row 15):
	 *  while a screen is attached the hand's queue is not the bar (§7.2), so a
	 *  tail queued here would be one nobody can see. *Nothing is on* was false
	 *  over a screen that is playing this hand's queue — the reason is the
	 *  reading, and the way out is the let-go. */
	const ON_SCREEN = "The music is on the screen — let go to queue here.";
	/** **Can *Play next* act?** — the hand's own queue is the bar: a tail rides
	 *  behind a queue, and while a screen is attached the hand's bar is the
	 *  screen's reading, so a tail queued here would be one nobody can see
	 *  (§7.2). */
	$: can_next = !!$queue$ && !$attached$;
	/** **The rows this subject earns**, in `§3.7`'s order — *Play next* for a
	 *  record, then *Add to a list…* (the component's own step) and the way to
	 *  the album (the caller's). A caller that brought its own `acts` (a list's
	 *  *Rename…* / *Delete list…*, a list row's *Move up* / *Take it off*) draws
	 *  those instead — and still gets *Play next* when its subject is a record
	 *  (`ListPage.svelte` hands the tail's entry with the subject). Each act is
	 *  `{id, word, run}`, and may carry its own mark (`path`, drawn from
	 *  `@comps/marks.js`), its own `title` and `disabled` — the design's ends of a
	 *  list are disabled rows, never hidden ones (`§3.6`), and a disabled row in a
	 *  menu is not a control standing in the flow. */
	$: menu_rows = [
		...(subject.after
			? [
					{
						id: "next",
						word: "Play next",
						path: PLAY,
						disabled: !can_next,
						title: can_next ? "Play next" : $attached$ ? ON_SCREEN : NOTHING_ON,
						run: () => play_next(subject.after),
					},
				]
			: []),
		...(acts ?? [
			{ id: "add", word: "Add to a list…", run: () => (step = "picker") },
			...(subject.go ? [{ id: "go", word: "Go to the album", run: subject.go }] : []),
		]),
	];

	/** A row's press: the way to a place closes the surface first, so the page
	 *  it opens is not drawn under a menu (`§3.7`). */
	function run(row) {
		if (row.id !== "add") on_close();
		row.run?.();
	}

	/** **Escape closes the top step only** (`docs/ui/chrome.md` §The ladder): a
	 *  picker that was the whole surface closes; a picker one step in goes back to
	 *  the rows; and the rows go out of the page (§3.7). **The rows' own rung was
	 *  missing** — `back()` set `step = "actions"` whatever step it was on, so an
	 *  Escape over a row's `⋯` did nothing at all (audit row 8's ladder: one press,
	 *  one level, and the level the press is on really closes). */
	function back() {
		if (at_picker) return on_close();
		if (step === "picker") return void (step = "actions");
		on_close();
	}
	function esc(e) {
		if (e.key !== "Escape") return;
		back();
	}
</script>

<svelte:window on:keydown={(e) => {
	esc(e);
	trap(e);
}} />

{#if step === "picker" && pose === "menu"}
	<!-- A desk's second decision is the top layer's (`--z-modal`): a menu cannot
	     nest a picker, and the family already has the one surface that can. -->
	<Modal on_close={back} label={picker_said(subject)}>
		<Picker {subject} {store} {rows} on_close={on_close} />
	</Modal>
{:else}
	<div class="layer" class:sheet={pose === "sheet"}>
		<!-- A press outside is a close, and a keyboard's is a button like any
		     other: the surface covers the screen so nothing under it is a target
		     by accident (`§3.7`). -->
		<button class="veil" aria-label="Close" on:click={on_close}></button>
		<div
			bind:this={surface}
			class="surface"
			class:sheet={pose === "sheet"}
			class:menu={pose === "menu"}
			role="dialog"
			aria-modal="true"
			aria-label={step === "picker" ? picker_said(subject) : subject_said(subject)}
			style={pose === "menu" ? `left: ${where.left}px; top: ${where.top}px` : ""}
		>
			{#if pose === "sheet"}
				<span class="grab" aria-hidden="true"></span>
			{/if}
			{#if step === "actions"}
				<p class="subject">{subject_said(subject)}</p>
				{#each menu_rows as row (row.id)}
					<!-- **The row's own words are its name** (`docs/ui/rilti.md` §5.1): the
					     menu's rows are one list of verbs, and a `aria-label` equal to the
					     word is the stable hook the pixel lane's reorder takes through the
					     menu (`§9`'s `playlist` patch: `button[aria-label="Move down"]`). -->
					<button
						class="row"
						class:drop={row.drop}
						disabled={row.disabled}
						aria-label={row.word}
						title={row.title ?? row.word}
						on:click={() => run(row)}
					>
						<span class="mark" aria-hidden="true">
							<svg viewBox="0 0 16 16" fill="currentColor">
								{#if row.id === "add"}
									<path d={PLUS} />
								{:else if row.id === "next"}
									<path d={PLAY} />
								{:else if row.id === "go"}
									<path d={DISC_OUT} /><path d={DISC_HOLE} />
								{:else if row.path}
									<path d={row.path} />
								{/if}
							</svg>
						</span>
						<span class="word">{row.word}</span>
					</button>
				{/each}
				{#if pose === "sheet"}
					<div class="foot">
						<button class="cancel" on:click={on_close}>Cancel</button>
					</div>
				{/if}
			{:else}
				<Picker {subject} {store} {rows} on_close={on_close} />
			{/if}
		</div>
	</div>
{/if}

<style>
	/* ── the plane and the veil ──────────────────────────────────────────── */

	/* The menu is the ladder's `--z-menu`, the sheet's `--z-sheet`
	   (`docs/ui/chrome.md` §The ladder): a menu over the page's furniture, a
	   sheet over a menu's plane, and neither over a modal — the picker's desk
	   pose is the top layer's (`Modal`), not a number that could be outbid. */
	.layer {
		position: fixed;
		inset: 0;
		z-index: var(--z-menu);
	}
	.layer.sheet {
		z-index: var(--z-sheet);
	}
	.veil {
		position: absolute;
		inset: 0;
		padding: 0;
		border: 0;
		background: none;
		cursor: default;
	}

	/* ── the menu at the desk: anchored at the press ─────────────────────── */

	.surface {
		box-sizing: border-box;
		color: var(--text-main);
		font: inherit;
	}
	.surface.menu {
		position: absolute;
		display: flex;
		flex-direction: column;
		min-width: 13em;
		max-width: min(18em, calc(100vw - 1em));
		padding: 0.3em;
		border: 1px solid var(--border);
		border-radius: 10px;
		background: var(--background);
		box-shadow: 0 12px 26px -16px oklch(0 0 0 / 0.6);
	}
	/* the subject: `.72em muted`, the quietest line in the surface — the rows
	   are what the hand came for */
	.subject {
		margin: 0;
		padding: 0.35em 0.6em 0.45em;
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.72em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.row {
		display: flex;
		align-items: center;
		gap: 0.6em;
		box-sizing: border-box;
		width: 100%;
		min-height: 2.6rem;
		padding: 0.45em 0.6em;
		border: 0;
		border-radius: 8px;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.row:hover,
	.row:focus-visible {
		background: color-mix(in srgb, var(--text-muted) 12%, transparent);
	}
	/* the design's `disabled with a title at the ends` (§3.6): still a row, just
	   not a press — the place cannot go further up or down */
	.row:disabled {
		opacity: 0.4;
		cursor: default;
	}
	.row:disabled:hover {
		background: none;
	}
	.row:active {
		background: color-mix(in srgb, var(--text-muted) 20%, transparent);
	}
	.mark {
		display: grid;
		place-items: center;
		flex: none;
		width: 1em;
		height: 1em;
		color: var(--text-muted);
	}
	.mark svg {
		width: 1em;
		height: 1em;
	}
	.word {
		overflow: hidden;
		font-size: 0.95em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	/* ── the sheet on a hand: the thumb's own half of the glass ──────────── */

	.surface.sheet {
		position: absolute;
		left: 0;
		right: 0;
		bottom: 0;
		display: flex;
		flex-direction: column;
		gap: 0.15em;
		max-height: 88%;
		overflow-y: auto;
		overscroll-behavior: contain;
		padding: 0.4em 1em calc(0.8em + env(safe-area-inset-bottom, 0px));
		border-top: 1px solid var(--border);
		border-radius: 1.1em 1.1em 0 0;
		background: var(--background-alt);
		box-shadow: 0 -10px 30px -20px oklch(0 0 0 / 0.6);
	}
	/* the grab rule: `<2em` wide, drawn rather than typed */
	.grab {
		align-self: center;
		width: 2em;
		height: 0.22em;
		margin: 0.1em 0 0.3em;
		border-radius: 999px;
		background: color-mix(in srgb, var(--text-muted) 40%, transparent);
	}
	/* a hand's rows are taller than a desk's: the thumb's target, not the
	   mouse's aim (`§3.7`: 52px against 44) */
	.surface.sheet .row {
		min-height: 3.05rem;
	}
	.surface.sheet .subject {
		font-size: 0.82em;
		padding: 0.2em 0.6em 0.5em;
	}
	.foot {
		display: flex;
		justify-content: center;
		margin-top: 0.4em;
		padding-top: 0.35em;
		border-top: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
	}
	.cancel {
		width: 100%;
		min-height: 3.05rem;
		padding: 0.5em;
		border: 0;
		border-radius: 8px;
		background: none;
		color: var(--text-main);
		font: inherit;
		cursor: pointer;
	}
	.cancel:hover {
		background: color-mix(in srgb, var(--text-muted) 10%, transparent);
	}
	.cancel:active {
		background: color-mix(in srgb, var(--text-muted) 18%, transparent);
	}
</style>
