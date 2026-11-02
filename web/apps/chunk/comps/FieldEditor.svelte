<script>
	/**
	 * **The field editor** (`docs/notes.md`, "The touch editor"): a title
	 * input, a chip row that names the parents and the shares, and a body that
	 * takes emoji and media insertion like the raw door always could
	 * (`typeout` below types the emoji into whichever field the writer is in,
	 * by the raw editor's own rule; the media door's embed is body syntax and
	 * takes `typeout_body`).
	 * `Edit.svelte` mounts it in place of the raw textarea — the door a phone
	 * always gets, and the default everywhere else.
	 *
	 * It never assembles a value. A save sends the fields it holds and the
	 * base they were read at (`pages/fields.js`), and the server splices them
	 * into the note that is there — so nothing the editor hides (the claim,
	 * the marker, the shares, props it has never heard of) can be lost by
	 * saving. A field edit queues like any other op, so this works offline
	 * too, and it is assembled on drain.
	 */
	import { CHUNK } from "@stores/resources/chunk.ts";
	import { onDestroy, tick } from "svelte";
	import { actions, db, draft_answered, parked } from "../store";
	import { user_claims } from "@stores/user";
	import { debounce, debounce_clear } from "@utils/timeout";
	import { fetchE } from "@utils/network";
	import { report } from "@stores/chrome";
	import { setStatus } from "@stores/status";
	import { owe } from "../owed.js";
	import { splice_selection } from "../pages/editor.js";
	import * as keys from "../pages/keys.js";
	import { type_edit } from "../pages/type_edit.js";
	import { refusal_sentence } from "./refusal.js";
	import { typeout_target } from "./typeout.js";
	import {
		can_edit_structure,
		can_write,
		candidates,
		descendants_of,
		fields_of,
		fit_run,
		level_short,
		next_level,
		patch_of,
		rejection_of,
		same_fields,
		share_names,
		shares_in_order,
		snapshot_of,
		titles_of,
		write_denied_sentence,
	} from "../pages/fields.js";

	/**
	 * The note this editor is over. **One editor per note**: `Edit.svelte` keys
	 * this component on the id (`{#key _id}`), so a note change is a fresh
	 * mount — none of the per-note state below (`fields`, `base`, `typed`)
	 * can cross into another note, and the page flushes this one before the
	 * key swaps it out.
	 */
	export let id;
	/**
	 * The fields a create opens on, before the box has answered for the note
	 * (`store.js`'s `actions.chunks.new`). `undefined` for a note that is
	 * already here: its fields come from the view.
	 */
	export let seed = undefined;
	/**
	 * **The fields the editor holds.** Exported because `Edit.svelte`'s
	 * preview binds them: a `bind:` to a name the child never exports is a
	 * silent no-op, and that is exactly why the right pane never followed the
	 * editor (the 2026-09-23 audit, CH-2). Its edits assign a whole new object
	 * — the body's `input` handler and `touched()` below, the title's
	 * `bind:value` (which writes *in place* but still invalidates the object
	 * for the parent bound to it, `svelte/internal`'s `safe_not_equal` calls
	 * any object changed, `field_editor.test.js`). Which is exactly why a
	 * snapshot of these fields is a copy and never the live object
	 * (`pages/fields.js`'s `snapshot_of`).
	 */
	export let fields = seed ?? { title: "", body: "", parents: [], access: [] };

	/** The view — the fields, and the `value_hash` a save is measured against */
	$: view$ = id ? db.subscribeTo(CHUNK.note(id)) : undefined;
	$: view = view$ ? $view$ : undefined;
	// The view is the one read this page *needs*: the sub may have been
	// created by the raw editor's heal machinery (request-on false), so ask
	// for it by name — fire-and-forget, exactly like `ChunkDetails`.
	$: if (id) db.maybe_request_update(CHUNK.note(id));

	/** `views/notes`: the picker's first list — cached, so it works offline */
	const notes$ = db.subscribeTo(CHUNK.view_notes, { init_with: [] });
	/** The graph around this note: what hangs off it, for "around me" */
	$: around$ = id ? db.subscribeTo(CHUNK.view_graph(id)) : undefined;
	$: around = id ? descendants_of($around$) : [];

	/**
	 * What the server last confirmed: what a save is compared against, kept as
	 * a **snapshot**, never the live object. The title's `bind:value` writes
	 * *in place* (`fields.title = this.value`), so an alias here would mutate
	 * with the very next keystroke: `dirty()` would compare the fields with
	 * themselves and no save would ever leave the editor (2026-09-24). A
	 * create's seed is already confirmed — its patch went out in
	 * `actions.chunks.new` — and the snapshot holds the same *value*, so
	 * `dirty()` still opens clean on it.
	 */
	let saved = snapshot_of(fields);
	/** The version those fields were read at — the base a patch carries */
	let base = undefined;
	/** The version the box has already shown us, so an echo isn't a move */
	let opened = undefined;
	/**
	 * **A save has landed and no view has named the version it made.** `base`
	 * is then the version the box held *before* that save, and a patch on it is
	 * not an edit: `DB::fast_forward_with` finds a base that is not the current
	 * value and a value that differs from it, keeps the note and puts the words
	 * in a **conflict copy** — answered with an ordinary `Ok`, so nothing here
	 * ever learns (`slepau/chunk/src/socket.rs`, `Outcome::Conflict`). A save's
	 * own reply names no version; only a view does. So while this stands,
	 * `save()` asks the box where the note is (`resync`) instead of sending on
	 * the base it has left behind. A view naming a different version clears it:
	 * that is a version the box has had, either our own echo or an edit of
	 * somebody else's the base is honestly stale against.
	 */
	let unconfirmed = false;
	/**
	 * Has the writer typed into this note? An echo must not eat their words —
	 * but **a seed is not typing** (`!!seed` was the bug): a create's seed is
	 * the fields the *box* was handed, not words the writer stood behind, so
	 * the note's own view replaces them (the 2026-09-23 audit, CH-1).
	 * `touched()` is the only thing that sets this, and only a confirmed save
	 * of the very fields the writer still holds clears it — a save that
	 * confirms *older* words leaves this standing, so its echo cannot replace
	 * the words that arrived while it was in flight.
	 */
	let typed = false;

	// A view arriving opens the editor on it — except the echo of the save
	// just confirmed, whose fields are already what the editor holds: it moves
	// the *base* alone (the branch below). A view never takes words nobody has
	// saved (`typed` is cleared by a save, not by a view): while the writer
	// is in the middle of a sentence, what the box has to say is a *base* —
	// the version their next save is measured against, and the reason a save
	// that raced somebody else becomes a conflict copy instead of an
	// overwrite.
	$: if (view) {
		const hash = view.value_hash;
		// A view naming a *different* version ends the wait for one: that is the
		// version a save has to be measured against now — our own echo, or an
		// edit of somebody else's that the base is honestly stale against. The
		// block also re-runs when `saved` moves (`save()`'s confirmation), which
		// is not a version arriving: `opened` is what tells the two apart.
		if (hash !== opened) unconfirmed = false;
		// The box has answered for this note, whatever branch below it takes:
		// the create's draft has done its job and stops being a draft
		// (`store.js`'s `draft_answered`). A create that was refused has no
		// view to reach here, so its words stay (`actions.chunks.new`).
		draft_answered(id);
		// **An echo of our own confirmed save.** The box's version holds
		// exactly what it confirmed (`saved`, the `sent` snapshot `save()`
		// took), so the base moves to it — and the fields are left alone,
		// because the writer may hold words that arrived after `sent` (the
		// race `save()` keeps `typed` for). Advancing the base is what makes
		// their next save an *edit* of this version: left stale,
		// `DB::fast_forward_with` finds a base that is not the current value
		// and a value that differs from it, and the words land as a conflict
		// copy beside the note instead of in it (2026-09-25). Checked before
		// `!typed`, because an echo can arrive after the confirmation retired
		// `typed` too — harmless there (the fields are the same value either
		// way), but the base must move all the same.
		if (hash !== opened && same_fields(fields_of(view), saved)) {
			opened = hash;
			base = hash;
		} else if (!typed) {
			if (hash !== opened) {
				opened = hash;
				base = hash;
				fields = fields_of(view);
				saved = snapshot_of(fields);
			}
		} else if (!base && hash) {
			// A create the box has just answered for: the writer's words stay
			// and the version is the base their next save needed.
			opened = hash;
			base = hash;
		}
	}

	// ── the picker: what may become a parent ───────────────────────────────
	/** Titles we already know, by id, from everything that has gone by */
	$: titles = titles_of([...$notes$, ...around, ...hits]);
	let picking = null;
	let query = "";
	/** The search's answer while typing — the one source that knows the words */
	let hits = [];
	const tickets = { n: 0 };
	const SEARCH_KEY = "field-search";
	const SETTLE_MS = 250;

	$: options = candidates({
		notes: $notes$,
		around,
		hits,
		query,
		self: id,
		exclude: fields.parents,
		cap: 8,
	});

	/**
	 * **What this reader may do with the note** — the box's own fence, read
	 * from the view so the screen never offers a write the box would refuse
	 * (`pages/fields.js`'s `can_write`/`can_edit_structure`). The island sits
	 * behind the shell's `Gate`, which resolves `/auth/user` before the editor
	 * is built, so `user_claims.user` is here by the time a view is.
	 *
	 * `!view` is a **create**: `Edit.svelte` opens no editor without a view or
	 * a create's seed, and a create is this writer's own note, so it is
	 * writable before the box answers. Once the view lands the level is the
	 * view's.
	 */
	$: may_write = !view || can_write(view, user_claims?.user);
	$: may_structure = !view || can_edit_structure(view, user_claims?.user);

	/**
	 * The share picker's options: the household's roster (`members` above),
	 * then the names the rows already hold, plus what is typed, plus `public`
	 * (`share_names`). **No cap**: the menu scrolls (`.menu`'s max-height),
	 * so a household of twenty is offered whole, roster names first. A roster
	 * that could not be fetched leaves the rows' names as the floor.
	 */
	$: share_options = share_names({
		view,
		notes: $notes$,
		around,
		members,
		query,
		exclude: fields.access.map((entry) => entry.user),
	});

	/**
	 * Search while typing, through the same door the chrome's overlay uses
	 * (`actions.chunks.search`, `POST /chunk/search`). Settled like that
	 * overlay's too: chunk answers one request every two seconds per address,
	 * and a keystroke is not a question.
	 */
	function ask(term) {
		debounce(
			() => {
				const q = String(term ?? "").trim();
				const ticket = ++tickets.n;
				if (!q) {
					hits = [];
					return;
				}
				actions.chunks.search(q).then(
					(rows) => {
						if (ticket !== tickets.n) return;
						hits = Array.isArray(rows) ? rows : [];
					},
					() => {
						// A refused search is not an empty world: the notes
						// already held are still candidates (a box with no
						// index, or no box at all).
						if (ticket === tickets.n) hits = [];
					},
				);
			},
			SETTLE_MS,
			SEARCH_KEY,
		);
	}
	onDestroy(() => debounce_clear(SEARCH_KEY));

	/**
	 * The household the share picker offers first: auth's own roster
	 * (`GET /auth/fed`'s `members`), asked on the tap that opens the picker,
	 * never on load. A read that refuses — a signed-out device, no auth,
	 * offline, chunk's own guest door with nobody home — leaves `members`
	 * empty and says nothing: the rows' names are still the floor, exactly as
	 * before this asked, and the next open may ask again.
	 */
	let members = [];
	let members_asking = null;
	function load_members() {
		if (members_asking) return;
		members_asking = fetchE("/auth/fed")
			.then((r) => r.json())
			.then((doc) => {
				if (Array.isArray(doc?.members))
					members = doc.members.map((m) => m?.user).filter(Boolean);
				return members;
			})
			.catch(() => {
				members_asking = null;
				return members;
			});
	}

	const open_picker = (what) => {
		picking = what;
		query = "";
		hits = [];
		if (what === "share") load_members();
	};
	const add_parent = (option) => {
		if (!may_structure) return;
		if (!option?.id || fields.parents.includes(option.id)) return;
		fields = { ...fields, parents: [...fields.parents, option.id] };
		query = "";
		hits = [];
		picking = null;
		touched();
	};
	const drop_parent = (parent) => {
		if (!may_structure) return;
		fields = { ...fields, parents: fields.parents.filter((p) => p !== parent) };
		touched();
	};

	/** Add a name the picker offered — a person, `public`, or free text */
	const add_share = (option) => {
		if (!may_structure) return;
		const name = option?.name;
		if (!name || fields.access.some((entry) => entry.user === name)) return;
		fields = {
			...fields,
			access: [
				...fields.access,
				{ user: name, access: option.access ?? "Read" },
			].sort((a, b) => (a.user < b.user ? -1 : a.user > b.user ? 1 : 0)),
		};
		query = "";
		hits = [];
		picking = null;
		touched();
	};
	/** A tap on the level cycles it: `r` → `w` → `a` → `r` */
	const cycle_share = (user) => {
		if (!may_structure) return;
		fields = {
			...fields,
			access: fields.access.map((entry) =>
				entry.user === user ? { ...entry, access: next_level(entry.access) } : entry,
			),
		};
		touched();
	};
	const drop_share = (user) => {
		if (!may_structure) return;
		fields = {
			...fields,
			access: fields.access.filter((entry) => entry.user !== user),
		};
		touched();
	};

	// ── the chip row, and what it does when it overflows ───────────────────
	/**
	 * **The row holds one line and collapses the shares' outer tail** (owner,
	 * 2026-10-06: *I think for the question we do option 3 collapse*). What does
	 * not fit among the shares hides behind one `+N` chip that stands where the
	 * cut falls; tapping it shows the real chips, wrapped, and taps again to put
	 * them back. The parents family is left whole — a parent is where the note
	 * hangs and a share is a reader, and hiding where it hangs reads worse than
	 * hiding a reader — and the two adders and the `public` chip never hide
	 * (`pages/fields.js`'s `fit_run`).
	 *
	 * The fitting decision is `pages/fields.js`'s `fit_run`, pure and celled.
	 * Everything here is the measurement glue around it, and it is written to
	 * do nothing when there is no layout: `offsetWidth` is undefined in the
	 * test world's stub DOM and in server rendering, so no width is ever
	 * recorded, `ready` stays false, and the row shows every chip and pushes
	 * nothing (`field_editor.test.js`).
	 */
	let row_el;
	/** The row's own width in px, 0 until layout has answered */
	let row_width = 0;
	/** The gap between two chips, in px — `getComputedStyle` where there is
	 *  one, the design's 0.4em at 16px root elsewhere */
	let gap_px = 6.4;
	/** The chips' widths by a stable key (`share:<user>`, `parent:<id>`,
	 *  `sentence`, `seed:parent`, `seed:share`, `more`). The cache only grows,
	 *  so a chip that is hidden now is remembered for a wider screen. */
	let widths = {};
	/** The collapsed row expanded open? The `+N` chip flips it */
	let expanded = false;
	/** **How many names the row's own layout has sent behind the cut**, over and
	 *  above what the arithmetic asked for. `fit_run` fits chips by their
	 *  measured widths; this is what the *laid-out row* answered instead — two
	 *  chips at two heights is a second line, and a second line is the one thing
	 *  the collapse exists to prevent (owner, 2026-10-06: *wasn't the point of
	 *  the wrap and + to NOT make another row?*). Each pass that still finds two
	 *  lines hides one more name, so the row converges on one line whatever the
	 *  arithmetic believed; it is cleared when the row's own width changes, or
	 *  when another set of families is on it. */
	let spill = 0;
	/** The families the row is showing, as one token: another set of them is
	 *  another row, and the layout's verdict about it starts over (`spill`). */
	let families = "";

	/**
	 * Read the row and its chips once: one pass over the row's own children,
	 * keyed by `data-key`, so a chip that is not on the row yet is simply not
	 * measured and the ones that were keep their width.
	 *
	 * **And read the row itself**: where the chips actually landed. Two chips on
	 * two `offsetTop`s is a row that took a second line — the fit's arithmetic
	 * was wrong about this row, so one more name goes behind the cut. Where
	 * there is no layout at all (`offsetTop` is undefined in the test world's
	 * stub DOM) nothing is read and nothing is hidden.
	 */
	const measure = () => {
		if (!row_el) return;
		const width = row_el.clientWidth || row_el.offsetWidth || 0;
		if (width !== row_width) {
			row_width = width;
			spill = 0;
		}
		if (typeof getComputedStyle === "function") {
			const style = getComputedStyle(row_el);
			const gap = parseFloat(style.columnGap || style.gap);
			if (Number.isFinite(gap) && gap > 0 && gap !== gap_px) gap_px = gap;
		}
		const next = {};
		const tops = new Set();
		for (const kid of row_el.children ?? row_el.childNodes ?? []) {
			if (!kid || kid.tag === "#text") continue;
			const key = kid.getAttribute?.("data-key");
			const px = kid.offsetWidth;
			if (key && typeof px === "number" && px > 0 && widths[key] !== px)
				next[key] = px;
			if (!(kid.getAttribute?.("class") ?? "").split(/\s+/).includes("chip"))
				continue;
			if (Number.isFinite(kid.offsetTop)) tops.add(kid.offsetTop);
		}
		if (Object.keys(next).length) widths = { ...widths, ...next };
		if (
			ready &&
			!picking &&
			!expanded &&
			tops.size > 1 &&
			spill < collapsible.length
		)
			spill += 1;
	};
	/**
	 * Watch the row. An action, not `onMount`: an action's mount runs with the
	 * element (and is skipped in server rendering), it may measure the row it
	 * is on, and its `destroy` is the row's own teardown. The observer is
	 * created only where there is one to create — `ResizeObserver` is absent
	 * in the test world's stub DOM.
	 */
	const watch_row = (node) => {
		row_el = node;
		measure();
		let observer;
		if (typeof ResizeObserver !== "undefined") {
			observer = new ResizeObserver(measure);
			observer.observe(node);
		}
		return { destroy: () => observer?.disconnect() };
	};

	// ── the fitting decision ───────────────────────────────────────────────
	/** The shares, `public` last (`pages/fields.js`'s `shares_in_order`) */
	$: shares = shares_in_order(fields.access);
	/** What may hide — every share but the pinned `public` */
	$: collapsible = shares.filter((entry) => entry.user !== "public");
	$: pinned = shares.filter((entry) => entry.user === "public");
	/** The chips that never hide, and so are spent from the budget first */
	$: fixed_keys = [
		...fields.parents.map((parent) => `parent:${parent}`),
		...(may_write ? [] : ["sentence"]),
		...(may_structure && !picking ? ["seed:parent", "seed:share"] : []),
	];
	$: fixed_width = fixed_keys.reduce((sum, key) => sum + (widths[key] ?? 0), 0);
	// ── the fit ────────────────────────────────────────────────────────────
	/** Is every width the decision needs known? (No layout ⇒ no.) */
	$: ready =
		!picking &&
		row_width > 0 &&
		fixed_keys.every((key) => Number.isFinite(widths[key])) &&
		shares.every((entry) => Number.isFinite(widths[`share:${entry.user}`]));
	/** **The gaps the fit has to carry itself** — the run's own, which
	 *  `fit_run` counts. Everything else on the row is a chip that never hides
	 *  or the elastic gap: those stand as `fixed_keys.length + 1` chips and the
	 *  gaps around them outnumber the chips that hide by exactly one, whichever
	 *  side of the row they fall on (the reader's sentence stands past the run,
	 *  the parents and the adders before it). */
	$: edges = fixed_keys.length + 1;
	$: budget = row_width - fixed_width - gap_px * edges;
	$: pinned_width = pinned.reduce(
		(sum, entry) => sum + (widths[`share:${entry.user}`] ?? 0) + gap_px,
		0,
	);
	$: if (families !== `${fields.parents.length}|${shares.length}`) {
		families = `${fields.parents.length}|${shares.length}`;
		spill = 0;
	}
	$: cut = ready
		? fit_run({
				widths: collapsible.map((entry) => widths[`share:${entry.user}`]),
				budget,
				gap: gap_px,
				stand_in: widths.more ?? 0,
				pinned: pinned_width,
			})
		: { visible: collapsible.length, hidden: 0 };
	/** **What the row draws, and what stands behind the cut**: the fit's answer
	 *  less the names the row's own layout found no room for (`spill`). */
	$: shown = expanded || !ready ? collapsible.length : Math.max(0, cut.visible - spill);
	/** The count the `+N` chip names — the names the cut holds while the row is
	 *  collapsed — and the reason the chip stays on the row once they are open
	 *  (as `−N`): a tap shows them and a tap again puts them back. */
	$: behind = ready ? collapsible.length - Math.max(0, cut.visible - spill) : 0;
	/** The chips the row draws, in order: the people that fit, the `+N` chip at
	 *  the cut, then `public` — which is rightmost, always. Expanded, the people
	 *  are whole and the `+N` chip stays to put them back. */
	$: row_items = [
		...(expanded || !ready ? collapsible : collapsible.slice(0, shown)),
		...(behind > 0 ? [{ more: behind }] : []),
		...pinned,
	];
	/** A change of families — or of the cut — is a reason to measure again,
	 *  once the DOM patch has landed (`tick`), so a chip that just mounted is
	 *  on the row. The cut is in the token so the `+N` chip's own width is
	 *  measured the moment it first appears, and so a row the layout has found
	 *  wrapped is read again after it hides one more name. */
	$: measure_again =
		`${fields.parents.length}|${shares.length}|${picking}|${expanded}|${behind}`;
	$: if (row_el && measure_again) tick().then(measure);

	// ── the save ───────────────────────────────────────────────────────────
	/** Is there anything the server hasn't been told? */
	const dirty = () => !same_fields(fields, saved);
	/** A save the box gave up on, or refused, is retried at most once */
	let retried = false;
	/**
	 * The server's reason while its refusal stands, or `undefined`. Set only by
	 * `refuse()` — a `"resend"` is the socket, not the server, and stays
	 * silent — and cleared the moment a save lands, which is the only thing
	 * that answers it. The editor renders it (`refused` in the markup below),
	 * once: the in-editor banner is where the writer is looking, so this door
	 * does **not** also push the stack (the notification card said the same
	 * sentence again, and the writer saw it twice — 2026-10-06). The raw
	 * door's refusal has only the stack to speak in; the field editor does not.
	 */
	let refused = undefined;

	const refuse = (reason) => {
		refused = reason;
	};

	/**
	 * One save: the fields the editor holds, against the base they were read
	 * at. The reply is the ordinary write path's — an `Ok`, or a sentence
	 * from the server — and the base is what makes a save that raced another
	 * writer a conflict copy instead of a silent overwrite.
	 *
	 * `report` is the chrome's tick (`docs/ui/chrome.md`, "The tick
	 * contract"): every HTTP write gets it inside `fetchE`, but this one goes
	 * over the socket, which has no such door — the same reason the raw
	 * editor wraps its own save (`Edit.svelte`).
	 */
	function save(on_success) {
		if (!may_write) return on_success?.();
		if (!id || !dirty()) return on_success?.();
		// **The base is a version the box has left behind.** A save landed and
		// no view has named the version it made, so a patch now is not an edit
		// of this note — it is a conflict copy the box answers with an `Ok`.
		// Ask where the note is, and send against what it names (`resync`).
		// **Unless the save never left the device.** Then the box has nothing
		// to name: the write is in this device's own queue (the app's journal,
		// or a socket's unsent messages), the base is still the version of
		// record, and the next patch is the same resource against the same
		// base — which is exactly the coalesce `Log::push_at` makes, newest
		// value and all four fields, the oldest base kept. Asking a box that
		// isn't there for a version is how an offline edit goes nowhere: the
		// read has no answer, and the words never leave the editor (the
		// owner's phone: *"it only saved the first edit I made after opening
		// the editor"*). `pages/fields.js`'s `still_queued` is the rule;
		// `store.js`'s `parked` is it wired to the two queues there are.
		//
		// A read that fails on the road that *is* open retries the save rather
		// than dropping it: the words stay in the editor and go out when the
		// box can be asked (`retry_save`, the give-up path below).
		if (unconfirmed && !parked(id))
			return resync(() => save(on_success), () => retry_save(on_success));
		// A snapshot, for two reasons: a keystroke during the flight must not
		// rewrite what was sent (the box's answer is compared against `saved`,
		// the confirmation that lands on success, never the live fields), and the confirmation that lands on success is this
		// same object — a confirmation that still aliased the fields would
		// swallow the next keystroke too.
		const sent = snapshot_of(fields);
		/** The version this save is measured against — what `owe` keeps, so the
		 *  local echo can tell the box's answer from a read that folded it back */
		const at = base;
		const patch = patch_of(sent, base);
		setStatus(
			report(
				db.send_promise({ resource: CHUNK.patch(id), value: JSON.stringify(patch) }),
			),
		).then(
			() => {
				retried = false;
				// The save landed: whatever the box last refused about these words
				// no longer stands.
				refused = undefined;
				// The box confirmed `sent`, so `sent` is what it holds — but that
				// says nothing about what the writer holds *now*. A keystroke that
				// landed while the save was in flight is still theirs: retiring
				// `typed` unconditionally would hand the next view echo — the
				// box's copy of `sent`, without that keystroke — the right to
				// replace it, and `dirty()` would then read the fields and the
				// confirmation as equal, so the words would never be sent at all
				// (the owner's word-loss race, 2026-09-25). A confirmation
				// retires `typed` only when the writer is still on what it
				// confirmed.
				saved = sent;
				// **The cards follow the words, not the box** (`owed.js`): a list
				// view is the box's rows, and with no socket there is nothing that
				// repaints them — so what was just saved is what every view draws,
				// until a version of the box holds it (`settle`, reached from
				// `store.js`'s `on_message`).
				owe(id, sent, at);
				// The box holds what it confirmed — a version with no name here
				// until a view names it (`unconfirmed`, `resync`).
				unconfirmed = true;
				if (same_fields(fields, sent)) typed = false;
				setStatus(Promise.resolve("Saved"));
				on_success?.();
			},
			([reason]) => {
				// What the rejection means is one rule, shared with the raw
				// editor's save (`pages/autosave.js`): the socket's own give-up
				// is not the server saying no, so the fields stay and the save
				// goes again. A refusal is the server's sentence, and one of
				// them can be ours: a save with no base against a note that
				// *is* here (`Patch::apply`), which to a fresh editor is our own
				// create landing between the keystroke and this save. One
				// re-read decides: if the box still holds the version it last
				// confirmed (`saved`), nothing of anybody else's has moved and
				// the write is ours to make against it; if it doesn't, the
				// server's sentence stands and nothing is overwritten.
				const verdict = rejection_of(reason, { retried });
				if (verdict === "resend") return retry_save(on_success);
				if (verdict === "reread") {
					retried = true;
					base = undefined;
					return resync(() => save(on_success), () => refuse(reason));
				}
				refuse(reason);
			},
		);
	}

	/**
	 * **The version the box names now, then the save that needs it.** The base
	 * is only ever a view's `value_hash` (`$: if (view)` above) — a save's own
	 * reply says the write landed and nothing about what the note is now — so
	 * the two moments a save needs a version it does not have are answered by
	 * asking for the note itself (`chunks/<id>`, the read the editor opens on,
	 * fire-and-forget reads and all): a save that landed while no echo named its
	 * version (`unconfirmed`), and a patch the box refused for naming no base at
	 * all (`rejection_of`'s `"reread"` — a create whose view has not arrived).
	 *
	 * The version is adopted **only when the box still holds what it last
	 * confirmed** (`saved`): that is this writer's own version, whatever they
	 * have typed since, so the words go on to be an *edit* of it. A view of
	 * somebody else's words is not ours to splice — `then` runs against the base
	 * we had, and the write is the honest conflict copy a lost race earns
	 * (`give_up` is the socket's own give-up: not the server saying no).
	 */
	function resync(then, give_up) {
		return db.send_promise({ resource: CHUNK.note(id) }).then(
			([v]) => {
				unconfirmed = false;
				if (typeof v?.value_hash === "string" && same_fields(fields_of(v), saved)) {
					opened = v.value_hash;
					base = v.value_hash;
				}
				return then();
			},
			() => give_up?.(),
		);
	}

	/** How long a save the socket gave up on waits before going again */
	const RETRY_MS = 3000;

	/**
	 * A save the socket gave up on is retried, not refused (`Edit.svelte`'s
	 * `retry` does the same for the textarea): while the socket says it is
	 * down, sending would only queue into the outage and time out again
	 * (WEB-2), so wait it out and look again. Keyed apart from the autosave,
	 * so a keystroke and a retry never replace each other.
	 */
	function retry_save(on_success) {
		debounce(
			() => {
				if (db.status) return retry_save(on_success);
				save(on_success);
			},
			RETRY_MS,
			`fields-retry:${id}`,
		);
	}

	/**
	 * Autosave, debounced like the raw editor's: a keystroke is not a write,
	 * half a second of them is. `retried` resets with each new intent — the
	 * one retry belongs to one race, not to the session.
	 */
	const AUTOSAVE_MS = 500;
	function touched() {
		if (!may_write) return;
		typed = true;
		retried = false;
		debounce(() => save(), AUTOSAVE_MS, `fields:${id}`);
	}
	onDestroy(() => debounce_clear(`fields:${id}`));
	onDestroy(() => debounce_clear(`fields-retry:${id}`));

	/** Save now: a close, a route change, the last word before leaving */
	export function flush(on_success) {
		debounce_clear(`fields:${id}`);
		save(on_success);
	}

	// ── the body control ───────────────────────────────────────────────────
	/** The body control — what the action and the seams below read and write. */
	let body_el;
	/**
	 * **The body's DOM writer for the update pass, and its guard.** A pass that
	 * changes nothing must not touch the control: `fields.body` lives in JS,
	 * and assigning the *same* string to a textarea is, per the HTML spec, no
	 * change at all — but "no change" is a promise only some engines keep
	 * when the value is re-assigned, and the owner reports the caret moving
	 * down a line at the end of an edit (CH-4, 2026-09-25). So the body is
	 * not a bound control: this action is what writes it on a pass, and it
	 * writes only when the value really differs, which makes a caret move over
	 * an unchanged value impossible. The first call seeds the control, which
	 * is what the binding's initial `set_input_value` used to do. `typeout`
	 * below and the key rules land their edits through the pipeline now
	 * (`../pages/type_edit.js`), so the control already holds the words and a
	 * view echo assigns `fields` and lands here like any other write — equal
	 * after an edit, and a real change for somebody else's edit, which is the
	 * one honest caret move. **This is what still earns it its place**: the
	 * echo from the box (another writer, another device) is a value this
	 * control never typed, and only the guarded action writes it without
	 * moving the caret over an unchanged string. The hack road no longer needs
	 * it — an `input`-carrying edit leaves the control equal — but the echo
	 * does.
	 */
	const keep_value = (node, value) => {
		const write = (v) => {
			const next = String(v ?? "");
			if (node.value !== next) node.value = next;
		};
		write(value);
		return { update: write };
	};
	/**
	 * A keystroke in the body is a whole new `fields` object and a touch of
	 * the autosave — never a write into the live object the preview and the
	 * snapshot hold. The control already has the character (the browser put
	 * it there before the event fired), so `keep_value`'s next update finds
	 * the value equal and writes nothing back over it.
	 */
	const body_input = (e) => {
		if (!may_write) return;
		fields = { ...fields, body: e.target.value };
		touched();
	};

	/**
	 * **Write a whole next value into the body** — the shape `land` and the key
	 * rules below share. The rule answers a whole next value and the caret, and
	 * `type_edit` lands it as a real edit at the value's own diff: the browser
	 * fires `input`, so `body_input` builds the new `fields` object (the preview
	 * and the binding follow) and `touched()` arms the debounced autosave —
	 * exactly as a typed character does, with no hand-called save. The caret
	 * the rule chose is seated after the insert. A control that is not there
	 * (SSR) still takes the value, for the fields it holds.
	 */
	const land_body = (next, caret) => {
		if (!body_el) {
			fields = { ...fields, body: next };
			touched();
			return;
		}
		type_edit(body_el, next, caret);
	};

	/**
	 * **The body's key rules, the raw door's own** (`../pages/keys.js`). The
	 * field editor's body *is* the note's body, so a Tab indents, a selection
	 * wraps in its pair, and an Enter on a `- ` line continues the list —
	 * exactly as in the textarea they may have come from. The rule answers a
	 * whole next value and the caret (not `land`'s insert-at-the-caret shape),
	 * so the write goes through `land_body`. `null` is the browser's key, and
	 * the handler leaves it alone.
	 */
	const body_keydown = (e) => {
		if (!may_write || e.key !== "Tab") return;
		const [next, caret] = keys.tab(
			e.target.value,
			[e.target.selectionStart, e.target.selectionEnd],
			{ outdent: e.shiftKey },
		);
		land_body(next, caret);
		e.preventDefault();
	};
	const body_keypress = (e) => {
		if (!may_write) return;
		const call = keys.keypress(
			e.target.value,
			[e.target.selectionStart, e.target.selectionEnd],
			e.key,
		);
		if (!call) return;
		land_body(call[0], call[1]);
		e.preventDefault();
	};

	// ── the imperative seams ───────────────────────────────────────────────
	/**
	 * **Which field the writer is in** — what a typeout asks (`typeout`
	 * below). Set by the controls' own `on:focus`, never cleared: a blurred
	 * control still holds the caret it was left at, and the last field the
	 * writer was in is where an emoji belongs. `undefined` when neither has
	 * been touched, which `typeout_target` reads as the title.
	 */
	let focused_field = undefined;
	/** The title control — what a typeout into the title reads and writes */
	let title_el;

	/**
	 * **Put the words where the rule says.** `typeout_target` has chosen the
	 * field and the caret; this is the one write both doors below share: the
	 * selection goes by the shared rule (`pages/editor.js`'s
	 * `splice_selection`), the words that just landed come back selected —
	 * exactly what the raw textarea's typeout leaves behind, so the two doors
	 * are the same edit with a different caret — and the edit is a real one
	 * (`pages/type_edit.js`), so the browser fires `input` and the field's own
	 * handler (`body_input` for the body, the title's `bind:value` and its
	 * `on:input`) builds the new `fields` and arms the autosave. Nothing is
	 * marked dirty by hand, and the person's own undo survives the emoji. A
	 * control that is not there (SSR) takes the value into `fields` alone.
	 */
	const land = (field, caret, text) => {
		if (!may_write) return;
		const el = field === "title" ? title_el : body_el;
		const words = String((field === "title" ? fields.title : fields.body) ?? "");
		const [next, after] = splice_selection(words, caret, text);
		if (!el) {
			fields = { ...fields, [field]: next };
			touched();
			return;
		}
		type_edit(el, next, after);
	};

	/**
	 * **Type into the field the writer is in** — the emoji's door, the field
	 * door's `editor_typeout` (`Edit.svelte`). *Which* field, and where in it,
	 * is `./typeout.js`'s one rule: the last control the writer focused, at
	 * its caret; the end of its text when they have not been in it; the title
	 * when they have been in neither.
	 *
	 * This is not a proxy for the raw door: **the body is the note's body**,
	 * and the title is its own field, so an emoji written here lands exactly
	 * where the raw textarea would have put it. The syntax does not change.
	 * The media door's words are body syntax and take `typeout_body` instead.
	 */
	export function typeout(text) {
		if (typeof text !== "string") return;
		const { field, caret } = typeout_target({
			title: fields.title,
			body: fields.body,
			focused: focused_field,
			caret: {
				title: [title_el?.selectionStart ?? 0, title_el?.selectionEnd ?? 0],
				body: [body_el?.selectionStart ?? 0, body_el?.selectionEnd ?? 0],
			},
		});
		land(field, caret, text);
	}

	/**
	 * **Type into the body, whatever has focus** — the media door's entry
	 * (`Edit.svelte`'s `add_media_from_selected`). An embed is body syntax
	 * (`(image/<id>)`, `(video/<id>)`, `/kurji/<id>`), and the title is a
	 * note's *name*, so choosing an image with the title focused must not
	 * write `!(…)` into the name: **the emoji follows the caret, an embed does
	 * not** (`./typeout.js`'s `embed`).
	 *
	 * The caret is the body's own — `body_selection`'s pair — read by the same
	 * rule `typeout` reads a field's (`./typeout.js`): its caret when the writer
	 * has been in the body, or left a selection there, and the end of its text
	 * otherwise. **The focus is named** (`focused: focused_field`): the body
	 * being the target says nothing about the caret, and reading the body as
	 * untouched is what sent every embed to the end of the note however the
	 * writer's cursor stood (owner, 2026-10-06: *selecting a media to enter in
	 * always appends at the end of the body instead of where the cursor is*).
	 * Whether the writer is in the title instead changes nothing here: an embed
	 * is body text, and the body's own pair is what the media door asked about
	 * — the same `[0, 0]` an unfocused control reports then reads as its end.
	 * `typeout`'s behaviour is untouched: this is the same edit with the body's
	 * target.
	 */
	export function typeout_body(text) {
		if (typeof text !== "string") return;
		const { field, caret } = typeout_target({
			title: fields.title,
			body: fields.body,
			focused: focused_field,
			embed: true,
			caret: {
				body: [body_el?.selectionStart ?? 0, body_el?.selectionEnd ?? 0],
			},
		});
		land(field, caret, text);
	}

	/**
	 * The **body** control's selection, or `null` when there is no body
	 * element. `Edit.svelte`'s media door asks: one file over a selection
	 * becomes a `/kurji/<id>` route, anything else lands as an embed.
	 *
	 * It stays the body's and does not follow the focus: the rule it serves is
	 * about *body* text, and a `/kurji/<id>` route or an `(image/<id>)` embed
	 * is body syntax. Handing it the title's selection instead would mint a
	 * route out of a few characters of a note's name — so what the media door
	 * reads is always the body's, whether or not the writer's caret has since
	 * moved to the title.
	 */
	export function body_selection() {
		if (!body_el) return null;
		return [body_el.selectionStart ?? 0, body_el.selectionEnd ?? 0];
	}

	/** Put the caret where the question is, when the picker opens */
	const focus = (node) => {
		node.focus();
		return {};
	};
</script>

<div class="fields">
	<!-- Both editable controls tell the phone not to guess: the raw textarea
	     has said `autocapitalize`/`autocorrect` off since forever
	     (`Edit.svelte`), and the field editor — the one the phone gets — said
	     neither (the audit's CH-4). The **title** stays `bind:value`: Svelte
	     gives a text input a guarded write, so the title cannot jump. The
	     **body** is written only by `keep_value` above (see its doc): Svelte
	     gives a textarea no such guard, and a pass that changes nothing must
	     not touch the control, whatever engine is holding the caret. Both
	     writing controls also carry `locked` **in the class attribute**, not
	     through `class:locked`: that directive is `classList.toggle` on the
	     element, and the test world's stub DOM has no `classList` to toggle
	     (`comps/field_editor.test.js`) — while `locked` is part of the markup
	     a cell and the eye both read. -->
	<input
		class={`title${may_write ? "" : " locked"}`}
		type="text"
		placeholder="Title"
		spellcheck="false"
		autocapitalize="off"
		autocorrect="off"
		readonly={!may_write}
		bind:this={title_el}
		bind:value={fields.title}
		on:focus={() => (focused_field = "title")}
		on:input={touched}
	/>

	<!-- **The server's refusal, in the editor.** `rejection_of`
	     (`pages/fields.js`) sorts a rejection; `"refuse"` is the server's own
	     sentence standing, and the fields are kept. A toast alone is not
	     enough on a phone — the editor *is* the screen and the notification
	     stack is a card behind this plate — so the sentence stands here,
	     beside the words it is about, saying they are still here, until a
	     save lands (`refused`, `save`). The one way on is a save again, by
	     hand. -->
	{#if refused}
		<div class="refused">
			<span class="refused-words">{refusal_sentence(refused)}</span>
			<button class="refused-retry" title="Save again" on:click={() => save()}
				>Try again</button
			>
		</div>
	{/if}

	<!-- **One row, parents and shares together, on one line.** A share chip is
	     the parent chip's shape — same `.chips` flex, same `chip-x` — because a
	     note's parent and a note's reader are the same kind of fact: an id or a
	     name at a level, each a tap to change. **When the row cannot hold every
	     share it collapses instead of wrapping** (owner, 2026-10-06: *I think
	     for the question we do option 3 collapse*): the shares' outer tail hides
	     behind one `+N` chip that stands where the cut falls, before `public` —
	     which is rightmost, always. The parents family is left whole, neither
	     adder ever hides, and nothing measured ⇒ nothing hidden (`fit_run`,
	     `measure` above). -->
	<div class={`chips${may_structure ? "" : " locked"}`} use:watch_row>
		{#each fields.parents as parent (parent)}
			<span class="chip parent" data-key={`parent:${parent}`}>
				<span class="chip-name">{titles.get(parent) ?? parent}</span>
				{#if may_structure}
					<button
						class="chip-x"
						title="Take this parent off"
						on:click={() => drop_parent(parent)}>×</button
					>
				{/if}
			</span>
		{/each}
		<!-- **The seed of each family stands at the middle** (owner, 2026-10-06:
		     *the +parent has to be on the left side … make the +parent and +share
		     always go towards the middle as if clicking on them grew the stack of
		     chips from each side*): `+ parent` closes the parents and `+ share`
		     opens the shares, both against the elastic room in between, so the stack
		     a tap grows comes out of the middle. `order`, in the stylesheet, says
		     where each stands — a single picker element stands in for whichever
		     adder was tapped. -->
		{#if may_structure && !picking}
			<button
				class="chip add parent"
				data-key="seed:parent"
				title="Put this note under another"
				on:click={() => open_picker("parent")}>+ parent</button
			>
		{/if}
		<!-- **One family holds each side of the row** (owner: *make all the parents
		     go on the left side and shares on the right*): this elastic gap takes
		     whatever room is left between them, so the parents hug the left edge and
		     the shares sit at the right of the line they are on. When the row is
		     full it collapses to nothing and the chips simply run on in order. -->
		<span class="gap" />
		{#if may_structure && !picking}
			<button
				class="chip add share"
				data-key="seed:share"
				title="Share this note with someone"
				on:click={() => open_picker("share")}>+ share</button
			>
		{/if}
		<!-- **The shares, and the cut when they do not all fit.** `row_items`
		     carries the people the row has room for, then the `+N` chip where the
		     cut falls, then `public` — rightmost always, and never behind the
		     cut. The revealed chips are the row's own: with their level disc and
		     `×`, not a reduced stand-in. -->
		{#each row_items as item (item.more ? "\u0000more" : item.user)}
			{#if item.more}
				<button
					class="chip add more"
					data-key="more"
					title={expanded ? "Show fewer shares" : "Show every share"}
					on:click={() => (expanded = !expanded)}
					>{expanded ? `−${item.more}` : `+${item.more}`}</button
				>
			{:else}
				<span class="chip share" data-key={`share:${item.user}`}>
					{#if may_structure}
						<button
							class="chip-level"
							title={`Change what ${item.user} may do`}
							on:click={() => cycle_share(item.user)}
							>{level_short(item.access)}</button
						>
						<span class="chip-name">{item.user}</span>
						<button
							class="chip-x"
							title="Stop sharing with this person"
							on:click={() => drop_share(item.user)}>×</button
						>
					{:else}
						<span class="chip-name">{item.user} · {level_short(item.access)}</span>
					{/if}
				</span>
			{/if}
		{/each}
		<!-- **A reader is told once, in the house's words, that the note is not
		     theirs to change** — rather than typing and meeting a refusal — and
		     the sentence stands in the parents-and-shares row, which is where a
		     note's reach is read at all (owner, 2026-10-06: *move that line that
		     only X can edit this into the parent/share row*). **A `Write` holder
		     gets no line there**: the row is theirs to read and not to move, and
		     the dimming alone says so (owner: *no row lines for write access,
		     just the dimmed*). -->
		{#if !may_write}
			<span class="denied-note" data-key="sentence"
				>{write_denied_sentence(view)}</span
			>
		{/if}
		{#if picking}
			<span class={`picker${picking === "share" ? " for-share" : ""}`}>
				<input
					class="find"
					type="text"
					placeholder={picking === "share" ? "Add a name…" : "Find a note…"}
					autocomplete="off"
					spellcheck="false"
					use:focus
					bind:value={query}
					on:input={(e) => picking === "parent" && ask(e.target.value)}
					on:blur={() => (picking = null)}
				/>
				<span class="menu">
					{#if picking === "share"}
						{#each share_options as option (option.name)}
							<button
								class="option"
								on:mousedown|preventDefault={() => add_share(option)}
							>
								<span class="option-name">{option.name}</span>
								{#if option.hint}
									<span class="hint">{option.hint}</span>
								{/if}
							</button>
						{:else}
							<span class="none">Type a name…</span>
						{/each}
					{:else}
						{#each options as option (option.id)}
							<button
								class="option"
								on:mousedown|preventDefault={() => add_parent(option)}
							>
								{option.title ?? option.id}
							</button>
						{:else}
							<span class="none">No note by that name</span>
						{/each}
					{/if}
				</span>
			</span>
		{/if}
	</div>

	<textarea
		class={`body${may_write ? "" : " locked"}`}
		placeholder="Write it down…"
		spellcheck="false"
		autocapitalize="off"
		autocorrect="off"
		readonly={!may_write}
		bind:this={body_el}
		on:focus={() => (focused_field = "body")}
		on:keydown={body_keydown}
		on:keypress={body_keypress}
		use:keep_value={fields.body}
		on:input={body_input}
	/>
</div>

<style>
	.fields {
		display: flex;
		flex-direction: column;
		gap: 0.6em;
		padding: 1em;
		height: 100%;
		box-sizing: border-box;
	}
	.title {
		font-size: 1.4em;
		font-weight: bold;
		background: var(--background-alt);
		color: var(--text-bright);
		border: 1px solid var(--border);
		border-radius: 0.5em;
		padding: 0.5em 0.7em;
		width: 100%;
		box-sizing: border-box;
	}
	.body {
		flex-grow: 1;
		min-height: 40vh;
		resize: none;
		background: var(--background-alt);
		color: var(--text-main);
		border: 1px solid var(--border);
		border-radius: 0.5em;
		padding: 0.7em;
		/* **Foot room**, so the caret can be brought up out of the keyboard's
		   way even with two words written: the raw door's own
		   `padding-bottom: 30em` (`Edit.svelte`'s `.textarea, .preview` rule),
		   and it lives *here*, inside the textarea's own scroll, because that
		   is where the raw textarea's room lives — inside the control's
		   scrollport. The plate's border and radius are only its edges; the
		   scroll is still the textarea's, so the padding is the same room in
		   the same place. On `.fields` it would mean scrolling the column:
		   the title and the chips would leave the top of the screen, which the
		   raw door's room never does. A long body still scrolls exactly as it
		   did — the padding only extends what there is to scroll into. */
		padding-bottom: 30em;
		font-family: inherit;
		font-size: 1em;
		line-height: 1.5;
		width: 100%;
		box-sizing: border-box;
	}
	.title:focus,
	.body:focus {
		outline: none;
		border-color: var(--border);
		/* water.css rings every focused `input`/`textarea`
		   (`box-shadow: 0 0 0 2px var(--focus)`, water.css around lines 1003
		   and 1042); the note's two writing controls clear it, exactly as the
		   raw door's `.textarea:focus` does. The picker's `.find` keeps its
		   ring below — it is a search field, not the note, and the ring is the
		   one sign of where a keystroke will go. */
		box-shadow: none;
	}
	.find:focus {
		outline: none;
		border-color: var(--border);
	}
	/* **A control a reader cannot type in says so before the first keystroke**:
	   the same field with muted edge and words — the theme's colour
	   (`optics/styles/index.css`'s `--border-muted`; `--text-muted` is
	   water.css's), never this component's own guess. The rule stands *after*
	   the focus rule on purpose: a locked field keeps its muted edge while the
	   caret is in it (tab reaches a read-only control). */
	.title.locked,
	.body.locked {
		border-color: var(--border-muted);
		color: var(--text-muted);
	}
	/* The refusal plate: the server's sentence and one way on. It sits in the
	   column so a phone's writer reads it, not a card behind the editor. */
	.refused {
		display: flex;
		align-items: center;
		gap: 0.6em;
		padding: 0.5em 0.7em;
		border: 1px solid var(--tone-bad);
		border-radius: 0.5em;
		background: var(--background-alt);
		font-size: 0.85em;
	}
	.refused-words {
		flex-grow: 1;
	}
	.refused-retry {
		margin: 0;
		padding: 0.3em 0.7em;
		border: 1px solid var(--border);
		border-radius: 0.5em;
		background: var(--background);
		color: inherit;
		font: inherit;
		cursor: pointer;
	}
	/* **One row, read from its two ends inward.** The parents hold the left and
	   the shares the right; each family's own adder is the one nearest the middle
	   (`+ parent` closes the parents, `+ share` opens the shares), and the elastic
	   gap takes whatever room is left between them, so the stack a tap grows comes
	   out of the middle (owner, 2026-10-06: *make the +parent and +share always go
	   towards the middle as if clicking on them grew the stack of chips from each
	   side*).

	   `order` and not the markup order, because **one picker element** stands in
	   for whichever adder was tapped: it cannot be in two places in the document,
	   and it must appear where its own adder stood. Nothing in this row is left at
	   the default order, or the picker would sort past it. */
	.chips {
		display: flex;
		flex-flow: row wrap;
		gap: 0.4em;
		align-items: center;
	}
	.chip.parent {
		order: 1;
	}
	.chip.add.parent,
	.picker {
		order: 2;
	}
	/* The elastic room between the two families — the whole of how the row is
	   divided. */
	.gap {
		flex: 1;
		order: 3;
	}
	.chip.add.share,
	.picker.for-share {
		order: 4;
	}
	.chip.share {
		order: 5;
	}
	/* **The `+N` chip stands inside the shares' own family**, at the cut — so it
	   sorts with them and before `public`, and the revealed chips open under it. */
	.chip.add.more {
		order: 5;
	}
	/* **The row is dimmed whenever it is not the structure holder's to move** — the
	   same sign the two writing controls wear, and the whole of what a `Write`
	   holder is told about it (owner, 2026-10-06: *make this row also be muted
	   when a user can't edit it* … *no row lines for write access, just the
	   dimmed*). The edge needs no muting of its own: it is `--border-muted`
	   already, and the controls a reader may not touch are not drawn at all. */
	.chips.locked .chip {
		color: var(--text-muted);
	}
	/* **The chip's ends are its controls.** A share chip is a capsule whose left
	   end is the level disc and whose right end is the `×`; a parent chip has
	   only the `×`, since it has no level (owner, 2026-10-06). Both discs are the
	   chip's own height and touch their ends — the capsule's rounded ends *are*
	   the discs' arcs — and **the chip has no padding of its own**: the ends are
	   the discs and the middle is the name's room, which carries its own
	   (`--chip-h` is the row's one height, below).

	   **No edge of its own** (owner, 2026-10-06: *remove the border from those*):
	   the ground and the discs are the shape, and the affordance is the discs'
	   colour — a hairline around a capsule whose ends are already two buttons said
	   nothing the buttons do not. */
	.chip {
		display: inline-flex;
		align-items: center;
		/* **One height for every chip in the row** — the capsule, the discs at its
		   ends and the two dashed adders alike (owner, 2026-10-06: *the chips
		   aren't the same size as the +parent +share … we need to coalesce this*).
		   `height`, not a padding, so a chip with two discs, with one, or with
		   none is the same size as an adder. */
		--chip-h: 2.5em;
		/* The edge is one number too: the border draws it and the discs subtract
		   it (a disc is the chip's *inner* height, below). */
		--chip-border: 1px;
		height: var(--chip-h);
		/* Half the height, so the ends are true semicircles — the same arc the
		   disc draws. */
		border-radius: calc(var(--chip-h) / 2);
		padding: 0;
		/* **A ground of its own, and an edge with very little of it** (owner,
		   2026-10-06: *make the background of the whole chip a bit more prominent
		   … and bring back the border (but with very little alpha)*). The ground is
		   half-way to the shade the discs wear, so the row reads as chips holding
		   two controls rather than as discs floating on the page; the edge is the
		   theme's own faint one, `--border-muted`. */
		background: oklch(from var(--button-base) l c h / 0.45);
		border: var(--chip-border) solid var(--border-muted);
		font-size: 0.85em;
		max-width: 14em;
	}
	.chip-name {
		padding: 0.25em 0.3em;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* **The two discs, the same size**: the level is a button a thumb cycles
	   (r → w → a) and the `×` is a button that ends the share. **Their colour is
	   what says they are buttons** (owner, 2026-10-06: *make the disks a bit more
	   prominent color wise so the user knows they can be clicked/tapped*): the
	   theme's own button shade, `--button-base`, lighter in the dark themes and
	   darker in the light one than the chip they sit in — a control under a thumb
	   has no hover to announce itself. The glyph stays muted so the *name* is the
	   bright thing between them. **A reader gets neither**: no discs and nothing
	   to tap — the controls are for whoever may actually change the shares (owner:
	   *the disks and the handling is JUST for whoever can actually change it*),
	   and the words (`rubend · w`) are all that stands there. */
	.chip-level,
	.chip-x {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		position: relative;
		flex: none;
		/* **The chip's inner height, not its height**: `index.css`'s `* { box-sizing:
		   border-box }` makes `--chip-h` count the 1px edge, so a disc that size
		   would run a pixel past each end (and nothing here clips it). Two pixels
		   under the chip's height, the circle *is* the capsule's arc. */
		width: calc(var(--chip-h) - 2 * var(--chip-border));
		height: calc(var(--chip-h) - 2 * var(--chip-border));
		margin: 0;
		padding: 0;
		border: 0;
		border-radius: 50%;
		background: var(--button-base);
		color: var(--text-muted);
		cursor: pointer;
		font: inherit;
	}
	.chip-level {
		font-weight: bold;
	}
	/* **A thumb gets a little more than the eye**: an invisible ring just outside
	   each disc. It is a pseudo-element on purpose — out of the flow, so the disc,
	   the chip and the row sit exactly where they do, and it leaves the chip
	   whole (there is no `overflow` to cut it: the discs fit their capsule now
	   that neither has an edge of its own). */
	.chip-level::after,
	.chip-x::after {
		content: "";
		position: absolute;
		inset: -0.15em;
	}
	.chip-level:hover,
	.chip-x:hover {
		background: var(--button-hover);
		color: var(--text-main);
	}
	/* **The two adders are chips with nothing inside them but their own words**, so
	   they carry the room a disc's chip gives away — the dashed edge is the one
	   chip's edge left in the row (a chip that names something has none), and its
	   own `--chip-h` is what makes it the chips' height.

	   **No `font` here.** `--chip-h` is in `em`, and an `em` inside a custom
	   property is resolved where the property is *used* — against the using
	   element's own font-size. `font: inherit` on a chip inherits the *row's* 1em,
	   not the chip's 0.85em, so the adder's `height: var(--chip-h)` came out 1.9 ×
	   16px against every other chip's 1.9 × 13.6px: an adder 18% taller than the
	   chips beside it (owner, 2026-10-06: *no they're still not the same size*).
	   The button keeps water.css's `font-family: inherit` and this chip keeps the
	   chip's own `font-size` from the rule above. */
	.chip.add {
		background: none;
		border: 1px dashed var(--border);
		color: inherit;
		cursor: pointer;
		margin: 0;
		opacity: 0.6;
		padding: 0 0.8em;
	}
	.chip.add:hover {
		opacity: 1;
	}
	/* **The reader's one sentence**: the note is not theirs to change. It stands
	   in the parents-and-shares row, where a note's reach is read. */
	.denied-note {
		order: 6;
		font-size: 0.85em;
		opacity: 0.8;
	}
	.option-name {
		display: block;
	}
	.hint {
		display: block;
		font-size: 0.75em;
		opacity: 0.6;
	}
	/* The picker floats over the body: it is a question asked of the chip row,
	   not a section of the note. */
	.picker {
		position: relative;
		display: inline-flex;
	}
	.find {
		background: var(--background);
		color: var(--text-main);
		border: 1px solid var(--border);
		border-radius: 1em;
		padding: 0.3em 0.7em;
		font-size: 0.85em;
		width: 12em;
	}
	.menu {
		position: absolute;
		top: 100%;
		left: 0;
		margin-top: 0.3em;
		/* The ladder's menu level (`--z-menu`, `water.css`). */
		z-index: var(--z-menu);
		display: flex;
		flex-direction: column;
		min-width: 14em;
		max-height: 40vh;
		overflow-y: auto;
		background: var(--background);
		border: 1px solid var(--border);
		border-radius: 0.5em;
		box-shadow: 0 6px 24px #0006;
	}
	.option {
		text-align: left;
		background: none;
		border: none;
		color: inherit;
		padding: 0.5em 0.7em;
		cursor: pointer;
		font-size: 0.9em;
	}
	.option:hover {
		background: var(--background-alt);
	}
	.none {
		padding: 0.5em 0.7em;
		font-size: 0.85em;
		opacity: 0.6;
	}
</style>
