<script>
	/**
	 * **The field editor** (`docs/notes.md`, "The touch editor"): a title
	 * input, a chip row that names the parents and the shares, and a body that
	 * takes emoji and media insertion like the raw door always could
	 * (`typeout` below types into the body by the raw editor's own rule).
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
	import { onDestroy } from "svelte";
	import { actions, db, draft_answered } from "../store";
	import { user_claims } from "@stores/user";
	import { debounce, debounce_clear } from "@utils/timeout";
	import { fetchE } from "@utils/network";
	import notifications from "@stores/notifications";
	import { report } from "@stores/chrome";
	import { setStatus } from "@stores/status";
	import { splice_selection } from "../pages/editor.js";
	import {
		candidates,
		descendants_of,
		fields_of,
		level_short,
		next_level,
		patch_of,
		rejection_of,
		same_fields,
		share_names,
		snapshot_of,
		titles_of,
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
	 * **May this viewer move the shares?** The note's owner, or someone an
	 * `Admin` `share:` line names — the same fence `DBChunk::try_clone_to`
	 * draws at the write. Anyone else sees the chips as words: the screen
	 * does not offer a write the box would refuse, and the fence itself stays
	 * the box's (`refuse()` shows the box's own word if it still says no).
	 */
	$: can_edit_access =
		!view ||
		(!!user_claims?.user &&
			(view.owner === user_claims.user ||
				(view.props?.access ?? []).some(
					(entry) =>
						entry.user === user_claims.user && entry.access === "Admin",
				)));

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
		if (!option?.id || fields.parents.includes(option.id)) return;
		fields = { ...fields, parents: [...fields.parents, option.id] };
		query = "";
		hits = [];
		picking = null;
		touched();
	};
	const drop_parent = (parent) => {
		fields = { ...fields, parents: fields.parents.filter((p) => p !== parent) };
		touched();
	};

	/** Add a name the picker offered — a person, `public`, or free text */
	const add_share = (option) => {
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
		fields = {
			...fields,
			access: fields.access.map((entry) =>
				entry.user === user ? { ...entry, access: next_level(entry.access) } : entry,
			),
		};
		touched();
	};
	const drop_share = (user) => {
		fields = {
			...fields,
			access: fields.access.filter((entry) => entry.user !== user),
		};
		touched();
	};

	// ── the save ───────────────────────────────────────────────────────────
	/** Is there anything the server hasn't been told? */
	const dirty = () => !same_fields(fields, saved);
	/** A save the box gave up on, or refused, is retried at most once */
	let retried = false;

	const refuse = (reason) =>
		notifications.addError({
			id: "fields",
			value: `Not saved — ${reason ?? "the box said no"}`,
		});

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
		if (!id || !dirty()) return on_success?.();
		// A snapshot, for two reasons: a keystroke during the flight must not
		// rewrite what was sent (the reread below compares the box's answer
		// against `sent`), and the confirmation that lands on success is this
		// same object — a confirmation that still aliased the fields would
		// swallow the next keystroke too.
		const sent = snapshot_of(fields);
		const patch = patch_of(sent, base);
		setStatus(
			report(
				db.send_promise({ resource: CHUNK.patch(id), value: JSON.stringify(patch) }),
			),
		).then(
			() => {
				retried = false;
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
				// re-read decides: if the fields that come back are the ones we
				// sent, nothing has moved and the write is ours to make; if they
				// aren't, the server's sentence stands and nothing is
				// overwritten.
				const verdict = rejection_of(reason, { retried });
				if (verdict === "resend") return retry_save(on_success);
				if (verdict === "reread") {
					retried = true;
					base = undefined;
					return db.send_promise({ resource: CHUNK.note(id) }).then(
						([v]) => {
							if (typeof v?.value_hash === "string" && same_fields(fields_of(v), sent)) {
								base = v.value_hash;
								return save(on_success);
							}
							refuse(reason);
						},
						() => refuse(reason),
					);
				}
				refuse(reason);
			},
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
	 * is what the binding's initial `set_input_value` used to do; `typeout`
	 * below writes the control itself (by the same rule, plus the selection),
	 * and a view echo assigns `fields` and lands here like any other write —
	 * equal after a typeout (the control already holds the words), and a real
	 * change for somebody else's edit, which is the one honest caret move.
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
		fields = { ...fields, body: e.target.value };
		touched();
	};

	// ── the imperative seams ───────────────────────────────────────────────
	/**
	 * Has the writer ever focused the body? A textarea nobody has touched
	 * reports its caret at 0, so a typeout with no writer's caret yet belongs
	 * at the **end** of the body, where reading stopped, not at its start.
	 */
	let body_focused = false;

	/** Where a typeout lands: the control's selection, once it has one */
	const body_caret = (text) => {
		const [s0, s1] = [body_el?.selectionStart ?? 0, body_el?.selectionEnd ?? 0];
		return body_focused || s1 > s0 ? [s0, s1] : [text.length, text.length];
	};

	/**
	 * **Type into the note's body** — the field door's `editor_typeout`
	 * (`Edit.svelte`). The words land at the body's caret, the selection
	 * replaced by the one shared rule (`pages/editor.js`'s
	 * `splice_selection`), and the words that just landed come back selected —
	 * exactly what the raw textarea's typeout leaves behind, so the two doors
	 * are the same edit with a different caret. The control's value and
	 * selection are written back — the value only when it really differs, the
	 * same one rule the action above follows — and the action's next update
	 * then finds the value equal and writes nothing, so the caret the write
	 * put there holds; the edit is marked dirty through `touched()`, so the
	 * ordinary autosave sends it.
	 *
	 * This is not a proxy for the raw door: **the body is the note's body.**
	 * `(image/<id>)`, `(video/<id>)` and `/kurji/<id>` are body text, and the
	 * server splices the editor's fields into the note that is there — so an
	 * emoji or an embed written here lands exactly where the raw textarea
	 * would have put it. The syntax does not change.
	 */
	export function typeout(text) {
		if (typeof text !== "string") return;
		const body = String(fields.body ?? "");
		const [next, caret] = splice_selection(body, body_caret(body), text);
		fields = { ...fields, body: next };
		if (body_el) {
			if (body_el.value !== next) body_el.value = next;
			body_el.selectionStart = caret[0];
			body_el.selectionEnd = caret[1];
		}
		touched();
	}

	/**
	 * The body control's selection, or `null` when there is no body element.
	 * `Edit.svelte`'s media door asks: one file over a selection becomes a
	 * `/kurji/<id>` route, anything else lands as an embed.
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
	     not touch the control, whatever engine is holding the caret. -->
	<input
		class="title"
		type="text"
		placeholder="Title"
		spellcheck="false"
		autocapitalize="off"
		autocorrect="off"
		bind:value={fields.title}
		on:input={touched}
	/>

	<!-- **One row, parents and shares together.** A share chip is the parent
	     chip's shape — same `.chips` wrap, same `chip-x` — because a note's
	     parent and a note's reader are the same kind of fact: an id or a name
	     at a level, each a tap to change. -->
	<div class="chips">
		{#each fields.parents as parent (parent)}
			<span class="chip">
				<span class="chip-name">{titles.get(parent) ?? parent}</span>
				<button
					class="chip-x"
					title="Take this parent off"
					on:click={() => drop_parent(parent)}>×</button
				>
			</span>
		{/each}
		{#each fields.access as entry (entry.user)}
			<span class="chip">
				{#if can_edit_access}
					<button
						class="chip-level"
						title={`Change what ${entry.user} may do`}
						on:click={() => cycle_share(entry.user)}>{level_short(entry.access)}</button
					>
					<span class="chip-name">{entry.user}</span>
					<button
						class="chip-x"
						title="Stop sharing with this person"
						on:click={() => drop_share(entry.user)}>×</button
					>
				{:else}
					<span class="chip-name">{entry.user} · {level_short(entry.access)}</span>
				{/if}
			</span>
		{/each}
		{#if !can_edit_access && fields.access.length}
			<span class="shared-note"
				>Only {view?.owner ?? "the owner"} can change who this is shared with.</span
			>
		{/if}
		{#if picking}
			<span class="picker">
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
		{:else}
			<button
				class="chip add"
				title="Put this note under another"
				on:click={() => open_picker("parent")}>+ parent</button
			>
			{#if can_edit_access}
				<button
					class="chip add"
					title="Share this note with someone"
					on:click={() => open_picker("share")}>+ share</button
				>
			{/if}
		{/if}
	</div>

	<textarea
		class="body"
		placeholder="Write it down…"
		spellcheck="false"
		autocapitalize="off"
		autocorrect="off"
		bind:this={body_el}
		on:focus={() => (body_focused = true)}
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
		font-family: inherit;
		font-size: 1em;
		line-height: 1.5;
		width: 100%;
		box-sizing: border-box;
	}
	.title:focus,
	.body:focus,
	.find:focus {
		outline: none;
		border-color: var(--border);
	}
	.chips {
		display: flex;
		flex-flow: row wrap;
		gap: 0.4em;
		align-items: center;
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 0.35em;
		padding: 0.25em 0.5em;
		border-radius: 1em;
		background: var(--background-alt);
		border: 1px solid var(--border);
		font-size: 0.85em;
		max-width: 14em;
	}
	.chip-name {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.chip-x,
	.chip.add {
		background: none;
		border: none;
		color: inherit;
		cursor: pointer;
		opacity: 0.7;
		padding: 0 0.1em;
		font-size: 1em;
		margin: 0;
	}
	.chip.add {
		opacity: 0.6;
		padding: 0.25em 0.6em;
		border: 1px dashed var(--border);
		border-radius: 1em;
	}
	.chip-x:hover,
	.chip.add:hover {
		opacity: 1;
	}
	/* The share chip's level control: a real button, so a thumb can cycle it
	   (r → w → a). It sits where the `×` sits on a parent chip, one tap each. */
	.chip-level {
		margin: 0;
		background: none;
		border: none;
		color: inherit;
		cursor: pointer;
		opacity: 0.8;
		padding: 0;
		font: inherit;
		font-weight: bold;
		min-width: 1em;
	}
	.chip-level:hover {
		opacity: 1;
	}
	.shared-note {
		font-size: 0.8em;
		opacity: 0.7;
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
		z-index: 5;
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
