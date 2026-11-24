<script>
	import { debounce, debounce_clear } from "@utils/timeout";
	import { at } from "../base";
	import {
		db,
		local_settings$,
		editing_id$,
		draft$,
		is_touch$,
		actions,
		marks,
	} from "../store";
	import notifications from "/common/stores/notifications";
	import { read_path } from "@stores/bridge";
	import {
		NOTICE,
		as_contents_key,
		decide,
		read_clipboard,
		read_pasted,
	} from "/common/clipboard.js";
	import { bodyToHtml, bodyTransform, mdToHtml } from "@utils/formatting";
	import { diagrams } from "@utils/diagrams";
	import { resolve_links } from "@utils/resolve";
	import { media_html } from "@utils/media_html";
	import Resolve from "@comps/Resolve.svelte";
	import Player from "@comps/Player.svelte";
	import { NOTE } from "../../talebox/cue.js";
	import { cast_of } from "../../talebox/stage.js";
	import { ask_cast, door$ } from "../../talebox/cast.js";
	import {
		applyDiff,
		fnv1a,
		plural,
		REGEX_CHUNK,
		REGEX_IMAGE,
		REGEX_MEDIA,
		REGEX_VIDEO,
	} from "@utils/utils";
	import { share_origin } from "@utils/origin";
	import { after_rejection } from "./autosave";
	import { can_write, fields_of, seed_of } from "./fields.js";
	import { user_claims } from "@stores/user";
	import ChunkDetails from "../comps/ChunkDetails.svelte";
	import FieldEditor from "../comps/FieldEditor.svelte";
	import { insert_body, INSERT_BUDGET } from "../comps/insert.js";
	import History from "./History.svelte";
	import Modal from "@comps/Modal.svelte";
	import Emojis from "@comps/Emojis.svelte";
	import TableHtml from "../comps/TableHTML.svelte";
	import { get } from "svelte/store";
	import { setStatus } from "@stores/status";
	import { report } from "@stores/chrome";
	import Takeover from "@comps/Takeover.svelte";
	import { onDestroy, onMount } from "svelte";
	import { in_front } from "../read";
	import { scale, fade, slide } from "svelte/transition";
	import UserPhotos from "../comps/UserPhotos.svelte";
	import MediaPicker from "../comps/MediaPicker.svelte";
	import { navigate } from "routing";
	import { splice_selection } from "./editor";
	import * as keys from "./keys.js";
	import { type_edit } from "./type_edit.js";
	export let id = undefined;
	let editor;

	$: _id = id || $editing_id$;

	// **The note's own cast press** (`docs/vidni.md` §7.12, §7.13): the editor's
	// action column carries one button that binds *this* note — `{record, kind,
	// title}` — and hands it to the shell (`ask_cast`). The verb and its sentence
	// are `stage.js::cast_of`'s, never a second wording. A note body's strip is
	// not a cast surface (the owner: *a note body gets no act*).
	$: note_deed = cast_of(NOTE);

	/**
	 * **Which editor** (`docs/notes.md`, "The touch editor"). The field
	 * editor is the one the web and the app get: a title, parent chips and a
	 * body, saved as a *patch* — nothing it hides can be lost, because it
	 * never assembles a value. The raw textarea stays for power users, where
	 * the block is text and the file is the interface, but it is **a device
	 * setting, not a door on the screen**: chosen in chunk's drawer
	 * (`comps/Drawer.svelte`), off the hot path, and offered on every screen —
	 * the phone included (owner's ruling, 2026-09-25). So this is the setting,
	 * *width-blind*: the drawer row is the backdoor from any device, and the
	 * screen must not decide which editor you get (`&& !$is_phone$` did: it
	 * silently forced the field editor on the phone that had asked for the
	 * textarea). The one thing a change of door owes is the outgoing editor's
	 * words — `swap_door` below.
	 */
	$: raw = !!$local_settings$?.raw_editor;

	/**
	 * A create opens on the fields it was made with (`store.js`'s
	 * `actions.chunks.new`), until the box answers with the note's view. The
	 * id is what ties them: another note's draft is not this editor's seed.
	 */
	$: seed = seed_of($draft$, _id);

	/** The fields the field editor holds (bound back for the preview) */
	let fields = undefined;

	/**
	 * **May this reader write this note?** Both doors need the same answer —
	 * the raw textarea offers its whole value, the field editor its fields and
	 * its typeouts — so it is one rule (`pages/fields.js`'s `can_write`, the
	 * box's own `try_clone_to` fence). The island sits behind the shell's
	 * `Gate`, which resolves `/auth/user` before the editor is built, so the
	 * claims are here before a view is.
	 *
	 * A **create** (`seed`, the draft this device made) is writable before the
	 * box has a view to answer with. An existing note with no view yet is
	 * **not** — the view is the note's own message and the level lives in it,
	 * and the safe reading of a note whose level is unknown is that it is not
	 * yours. (The field editor can read `!view` as a create because `Edit.svelte`
	 * mounts it only when a view or a seed is here; the raw door's `value` can
	 * arrive ahead of the view, so it asks about the seed by name.)
	 */
	$: may_write = !!seed || (!!view && can_write(view, user_claims?.user));
	/** The field editor itself — a close asks it to flush */
	let field_editor;
	/** The preview pane's words, recomputed below — per note, like `fields` */
	let preview_html;
	let preview_title;

	/**
	 * **A note change resets everything this page holds *for* a note.** The
	 * child's own per-note state (`fields`, `base`, `typed`) dies with the
	 * `{#key _id}` below, but `fields` here is a *copy* of it — bound back
	 * with `bind:fields` — and it outlives the editor that filled it: a fresh
	 * `FieldEditor` receives it as its initial prop, over its own default
	 * (`seed ?? …`, which applies only to `undefined`). A create then opened
	 * on the *previous* note's fields and the preview rendered the same
	 * stranger's words (the owner's flash, 2026-09-25).
	 * `last_sent_value`/`last_sent_was_save` are the same kind of fact — what
	 * *this* note's box confirmed — and belong to the note as much as the
	 * fields do.
	 */
	let held_id = undefined;
	$: if (held_id !== _id) {
		held_id = _id;
		fields = undefined;
		preview_title = undefined;
		preview_html = undefined;
		last_sent_value = "";
		last_sent_was_save = false;
	}

	/**
	 * **A move to another note flushes the field editor being left.** Its
	 * per-note state — `fields`, `base`, `typed`, and the autosave debounce
	 * keyed to the note — unmounts with the `{#key}` below, and that child's
	 * `onDestroy` clears its timer without sending it: the words typed in the
	 * last half-second before the click would leave with the child. The flush
	 * below happens while the child is still the one bound, so it clears its
	 * own timer and saves the fields it holds against the id it was typed
	 * into. Only a move *to* another note: a close has its own flush
	 * (`close`, `open_history`), and sending a second patch on a base the
	 * first one has already moved would earn a conflict copy, not a save. The
	 * raw textarea needs no help — its debounce lives on this page and
	 * already carries the id it was typed into (`update_value_debounce`).
	 */
	let open_note = undefined;
	$: swap_note(_id);
	function swap_note(now) {
		if (open_note === undefined) {
			open_note = now;
			return;
		}
		if (now === open_note) return;
		open_note = now;
		if (now) field_editor?.flush();
	}

	// Clear editor when opening new view
	$: if (_id && editor) editor.value = "";

	// Subscribe to value
	$: value$ = _id ? db.subscribeTo(`chunks/${_id}/value`) : undefined;
	let value$;
	$: value = value$ ? $value$ : undefined;

	// Subscribe to diff. Push-only, never re-requested (not even on reconnect):
	// a diff can't be answered without a base — chunk refuses a bare request
	// for `…/value/diff` (an id-less Err the socket drops silently), so asking
	// would only cost three refusals per reconnect. The view's hash heal below
	// is how a lost diff is recovered instead.
	$: diff$ = _id
		? db.subscribeTo(`chunks/${_id}/value/diff`, { request_on: false })
		: undefined;
	$: diff = diff$ ? $diff$ : undefined;

	// Last value we know the server has (arrived whole, or saved successfully)
	let last_sent_value = "";
	// Was `last_sent_value` set by a save whose broadcast hasn't come back yet?
	// While true, a view/value_hash mismatch is a stale view, not a lost diff —
	// re-fetching now races our own write and can revert the editor to the
	// pre-save value. Cleared once the view confirms our hash.
	let last_sent_was_save = false;

	// Subscribe to the view. The page renders `fields_of(view)` in **both**
	// doors and its value-hash heal below reads `view.value_hash`, so asking
	// for it is the page's own business — the raw door mounts no
	// `FieldEditor`, and leaving the ask to a child is what put `undefined` in
	// that door's pane. `"undefined"` asks exactly when the store holds no
	// view yet; it must not be `false`, because a resource keeps its *first*
	// subscriber's options (`socket.ts`'s `if (!sub)`), and a `false` created
	// here would leave the field door's resource with no asker at all.
	// …and asked for again on every reconnect: a diff lost while the socket was
	// down is caught by the hash heal below, but only when a fresh view arrives,
	// which nothing guaranteed until somebody's next edit (WEB-5)
	$: view$ = _id
		? db.subscribeTo(`chunks/${_id}`, { request_on: "undefined", request_on_reconnect: true })
		: undefined;
	$: view = view$ ? $view$ : undefined;

	/**
	 * **The door opens on this note's own message, and on nothing else.** The
	 * field editor renders *fields*, and its fields are the view's
	 * (`fields_of(view)`) — or, for a create, the draft's own seed. The raw
	 * textarea's text *is* the note's value: nothing in JS assembles a note
	 * out of fields, so no seed-shaped substitute for the value exists, and
	 * the raw door is ready when the value is. The seed is kept in both
	 * doors because a create is an instant (`store.js`'s `actions.chunks.new`:
	 * the editor opens on those fields at once) — the raw door's pane shows
	 * it; it is never the textarea's text.
	 *
	 * `value` arriving while the field door was open used to open it on
	 * whatever fields the page still held from the note before — the owner's
	 * flash: a note's value is not the field editor's message (2026-09-25).
	 * Nothing renders until the note's own message is here; an unknown note
	 * is not an open editor.
	 */
	$: open = raw ? !!(value || seed) : !!(view || seed);

	// ── Marking the note open in front (`docs/notes.md`, "What is new for
	// me") ── **Opening a note *is* reading it**, and the editor is the only
	// page where a note is open in front: the read names this note, at the
	// `modified` its `chunks/{id}` view carries (`ViewType::Edit`,
	// `db/view.rs`). Listing is not reading — the well and the flat notes page
	// draw rows and mark none of them (`read.js`), so opening a parent no
	// longer raises the mark past every child. **A read you did not do is worse
	// than a gear you did not clear** — a hidden window, an unfocused one, or
	// the editor behind another island marks nothing. Nothing open (`view`
	// undefined) is nothing to name.
	let front = in_front();
	$: if (front && view) marks.mark({ chunk: view.id, modified: view.modified });

	// In front is "the window is visible and focused", read at the moment it
	// is asked: the page hears about it on the two events below, and a blur or
	// a hidden tab that finds a read still owed says it now, while it is
	// honestly a note this device had open in front.
	function sync_front() {
		const was = front;
		front = in_front();
		if (was && !front) marks.flush();
	}

	onMount(sync_front);
	// Closing or leaving the note spends the read now rather than losing it.
	onDestroy(() => {
		marks.flush();
	});

	// Heal editor desync: if a diff got lost (lag, reconnect), the hash of
	// our value won't match the server's. Only trust this when the editor
	// is clean (no unsent local edits), otherwise we'd wipe ongoing typing.
	// After a save the view's hash is stale until our write's broadcast
	// comes back around — that's not a desync, so wait for the view to
	// confirm (or move on) rather than re-fetching against a write that may
	// not have landed yet.
	$: if (view?.value_hash && editor && editor.value === last_sent_value) {
		if (String(fnv1a(editor.value)) === view.value_hash) {
			last_sent_was_save = false;
		} else if (!last_sent_was_save) {
			db.send({ resource: `chunks/${_id}/value` }, (v) => {
				if (editor) {
					editor.value = v;
					last_sent_value = v;
					last_sent_was_save = false;
				}
			});
		}
	}

	// Set editor value when chunk arrives
	$: if (value && editor) {
		// Fill editor if it's empty, or if chunk has a negative no_edit field
		// (used to indicate that it's an update to other UI components and not this one)
		if (!editor.value) {
			editor.value = value;
			last_sent_value = value;
			last_sent_was_save = false;
		}
	}

	// Update editor value when diff arrives, usually an update from another user typing
	$: if (diff && editor?.value) {
		let s = [editor.selectionStart, editor.selectionEnd];
		const [right, _s] = applyDiff(editor.value, diff, s);

		editor.value = right;
		editor.selectionStart = _s[0];
		editor.selectionEnd = _s[1];
	}

	// Update preview if enabled
	/**
	 * **The preview pane answers to this device, not to its width.** It used to
	 * be the wide screen's by default (`wants_preview || !$is_phone$`), which
	 * forced it open on a desktop and shut on a phone — the same width-decides
	 * call the raw door had, in the same file (owner's ruling, 2026-09-25).
	 * `explicit_preview` is that device's own word, kept in `local_settings$`
	 * like the door, and the eye below flips it from *any* screen (it used to
	 * be offered to phones only, because the pane was never off anywhere else).
	 */
	$: showing_preview = !!$local_settings$?.explicit_preview;

	// **Both doors' previews are the same reader's view** (`docs/notes.md`):
	// line 1 is the title, set as the page's heading, and the body goes through
	// the same renderer the public page uses. The field door renders the fields
	// it holds; the raw door's textarea holds a whole note *unsaved*, so its
	// regions come from the box's view instead — `fields_of(view)`, the title
	// and the body the server's own extraction read where the bytes are — and
	// the trailing block never reaches the pane. The raw textarea still shows
	// the whole note: the block is the door's nature (CH-3), not the preview's.
	// A create with no view yet falls back to its seed, like the field door.
	// The *diff* is what stays raw on purpose — a repair tool shows the whole
	// truth, block included.

	/**
	 * The raw door's body renderer: the same body → HTML as `bodyToHtml`,
	 * except chunk links point at this editor (`at('/edit/<id>)`) rather than
	 * the public page — the raw branch's one difference, kept.
	 */
	const raw_body_html = (body) => {
		const v = body ? bodyTransform(body) : undefined;
		return v && mdToHtml(v.replace(REGEX_CHUNK, (m, cid) => `(${at(`/edit/${cid}`)})`));
	};
	$: {
		if (id || showing_preview) {
			const shown = raw ? (view ? fields_of(view) : undefined) : fields;
			preview_title = shown?.title ?? seed?.title;
			const body = shown?.body ?? seed?.body ?? "";
			// Always a string: `bodyToHtml("")` is `null` (SSR prints "null", the
			// browser renders it empty) and `raw_body_html("")` is `undefined`
			// (the client's `innerHTML` prints the word). The pane's empty state
			// is an empty pane.
			preview_html = (raw ? raw_body_html(body) : bodyToHtml(body)) ?? "";
		}
	}

	// This function is called by close to save hastly.
	/**
	 * **Save now, whichever editor is open.** The raw textarea's pending save
	 * is set by its own debounce (`update_value_debounce`); the field editor
	 * keeps its own and is asked to flush. Called before anything that moves
	 * the page — a close, a route change — because the timer belongs to the
	 * note it was typed into. The door is named by the caller, not read from
	 * `raw`: a swap has already flipped the pose by the time the flush runs, so
	 * the door being *left* is the caller's to name.
	 */
	let raw_save_now = undefined;
	const save_now = (raw_door, on_success) => {
		if (!raw_door) return field_editor?.flush(on_success);
		raw_save_now ? raw_save_now(on_success) : on_success?.();
	};
	let update_value_hastly = (on_success) => save_now(raw, on_success);

	/**
	 * **A door swap is a save boundary.** The door changes only by the writer's
	 * own hand (the drawer's row), and the outgoing editor's words must land
	 * before it unmounts: the field editor clears its own autosave on destroy
	 * without flushing it, and the textarea's timer belongs to a note the swap
	 * may have just hidden. Reactive statements run before the fragment patch,
	 * so the outgoing editor is still the one that answers.
	 * `undefined` is the first cycle *opening* a door, not leaving one.
	 */
	let open_door = undefined;
	$: swap_door(raw);

	function swap_door(now) {
		if (open_door === undefined) {
			open_door = now;
			return;
		}
		if (now === open_door) return;
		const left = open_door;
		open_door = now;
		save_now(left);
	}

	function close() {
		if (all_off()) {
			return;
		}
		if (id) {
			update_value_hastly(() => window.history.back());
		} else if ($editing_id$) {
			// **The last word before leaving.** A keystroke's save is debounced
			// half a second and the editor that holds it unmounts with
			// `$editing_id$` — so flush first, for the field editor and the
			// textarea alike. Without it, closing the overlay within half a
			// second of typing dropped those words on the floor.
			update_value_hastly();
			$editing_id$ = undefined;
			db.maybe_request_views();
		}
	}
	// Sharing a note shares its media too — the same ids the claims
	// reconciler states to kurji — so the toast says what the link carries.
	// Only well-formed media ids count (four quint groups), like the server.
	function carries() {
		const v = editor?.value || value || "";
		const ids = new Set();
		for (const regex of [REGEX_IMAGE, REGEX_VIDEO, REGEX_MEDIA])
			for (const [, id] of v.matchAll(regex))
				if (id.split("_").length === 4) ids.add(id);
		return ids.size
			? ` — it carries ${plural(ids.size, "picture")} with it.`
			: ".";
	}
	// `share_origin`, not `location`: in the app the page's origin is the
	// webview's, and a share link built from it is a link nobody else can open.
	function share_static() {
		navigator.clipboard.writeText(`${share_origin()}/page/${_id}`).then(
			() => notifications.add(`Public page link copied${carries()}`),
			() => notifications.addError("Couldn't copy, select it by hand."),
		);
	}
	function copy_id() {
		navigator.clipboard.writeText(_id).then(
			() => notifications.add("Id copied."),
			() => notifications.addError("Couldn't copy, select it by hand."),
		);
	}
	/**
	 * **The history door opens a panel, not a route.** It used to navigate to
	 * `/history/:id`, and navigating unmounts this editor: the note you were
	 * writing left the screen to show you the note you were writing, and the
	 * field editor's half-second debounce went with it (owner, 2026-10-05: no
	 * button in this column should ever take you out of editing the note).
	 *
	 * `/history/:id` stays a route — the trash links to it for a note whose
	 * editor is not open (`pages/Trash.svelte`) — and `History`'s `embedded`
	 * is the whole difference between the two doors: here the panel draws no
	 * arrow of its own and offers no "Open the note", because you never left
	 * it. The way out is the editor's own: its X, which stands above this
	 * panel, and the wash beside the plate on a desk.
	 *
	 * The history rail button opens the house dialog (`Modal`): a finger gets
	 * the screen (`Modal`'s `full`), a desk a plate hung off the left edge over
	 * the wash — the pose is the pointer's (`is_touch$`), never the width. The
	 * pickers go down with it: the wash covers the screen they float over, and
	 * Escape closes the panel first (`all_off`, then `close`).
	 */
	function open_history() {
		showing_history = !showing_history;
		showing_emojis = showing_media = showing_table = false;
	}

	/**
	 * The one write the editor owes per note: the newest text sent for it,
	 * until the server says it has it. Not a queue — a value write is the
	 * whole note, so the newest text supersedes anything before it — and it is
	 * what a retry carries, so a late rejection of an older text can never put
	 * that older text back over a newer one.
	 */
	const unacked = {};
	/** How long a save the socket gave up on waits before going again */
	const RETRY_MS = 3000;

	/**
	 * The save. It is the one write in the system that goes over the socket
	 * rather than through `fetchE`, so it reports to the chrome by hand —
	 * `send_promise` for exactly that reason, since `report` takes a promise
	 * and the callbacks below are otherwise unchanged.
	 *
	 * This is *the* tick: an autosave landing here is what rolls the gear into
	 * the corner for a beat, and a save that doesn't land is what parks it
	 * there (docs/ui/chrome.md, "The tick contract").
	 *
	 * A save that comes back rejected does not take what you typed with it:
	 * `./autosave.js` decides, by the sentence, whether the socket merely gave
	 * up (keep the words, go again) or the server said no (its text is the
	 * note's truth again — yours goes to the clipboard first). `id` comes from
	 * the caller, not `_id`: a save may be answered, or retried, after the box
	 * has moved on to another note.
	 */
	function update_value(value, on_success, id = _id) {
		if (!may_write) return on_success?.();
		unacked[id] = { value, then: on_success };
		report(db.send_promise({ resource: `chunks/${id}/value`, value })).then(
			([v, sub]) => {
				if (unacked[id]?.value === value) delete unacked[id];
				sub?.set(value);
				if (id === _id) {
					last_sent_value = value;
					last_sent_was_save = true;
				}
				setStatus(Promise.resolve("Saved"));
				on_success?.();
			},
			([reason, sub]) => {
				const here = id === _id && editor;
				const r = after_rejection(reason, {
					typed: here ? editor.value : value,
					saved: sub ? get(sub) : undefined,
				});
				if (r.resend) {
					// Unless a newer save of this note is out — its own reply decides
					if (unacked[id]?.value === value) retry(id);
					return;
				}
				// The server said no. Its text is the note's truth again, but what
				// you typed leaves the box only once it is safe in your clipboard;
				// if that fails it stays where it is and the card says so —
				// reverting first would be the very loss this guards against.
				const revert = () => {
					if (id !== _id || !editor || !sub) return;
					const v_ = get(sub);
					sub.set(v_);
					editor.value = v_;
					last_sent_value = v_;
					last_sent_was_save = false;
				};
				// One card, updated in place: a note the server keeps refusing must
				// not stack one per keystroke
				const say = (tail) =>
					notifications.addError({
						id: "autosave",
						value: `Not saved — ${reason}.${tail ? ` ${tail}` : ""}`,
					});
				if (!r.copy) {
					revert();
					say();
					return;
				}
				(navigator.clipboard
					? navigator.clipboard.writeText(r.copy)
					: Promise.reject()
				).then(
					() => {
						revert();
						say("Your text is in your clipboard.");
					},
					() => say("Copy your text out by hand."),
				);
			},
		);
	}

	/**
	 * Go again, on the note's own timer so it never races a keystroke's save
	 * (`debounce` keys on the id, and the box's newest text is what gets sent).
	 * While the socket says it is down, sending would only queue into the
	 * outage and time out again (WEB-2); wait it out and ask later instead.
	 */
	function retry(id) {
		debounce(
			() => {
				const owed = unacked[id];
				if (!owed) return;
				if (db.status) return retry(id);
				const value = id === _id && editor ? editor.value : owed.value;
				update_value(value, owed.then, id);
			},
			RETRY_MS,
			id,
		);
	}

	function update_value_debounce(value) {
		if (!may_write) return;
		// Captured now: the timer fires after the box may have moved on, and the
		// last half-second of typing belongs to the note it was typed into
		const id = _id;
		debounce(
			() => {
				update_value(value, undefined, id);
			},
			500,
			id,
		);
		raw_save_now = (on_success) => {
			// Clear the debounce
			debounce_clear(id);
			// Then update with the value
			update_value(value, on_success, id);
		};
	}
	function get_editor(e) {
		let _editor = e ? e.target : editor;
		let selection = [_editor.selectionStart, _editor.selectionEnd];
		let v = _editor.value;
		return [v, selection];
	}
	/**
	 * **A typeout, whichever door is open, and whichever kind of words.** The
	 * emoji picker and the media insert both come through here. **The emoji
	 * follows the caret; an embed does not.**
	 *
	 * The emoji's words land where the caret is: the raw textarea types at its
	 * own caret (and its whole-value save follows), the field editor at the
	 * field the writer is in (`FieldEditor.typeout`, which dirties the patch
	 * autosave). The media door passes `embed`, so its words take
	 * `FieldEditor.typeout_body` and land in the **body** whatever has focus —
	 * `(image/<id>)`, `(video/<id>)` and `/kurji/<id>` are body syntax, and a
	 * note's *name* must never capture an embed. The raw door has one field,
	 * the whole value, so its caret is body text already and `embed` changes
	 * nothing there. Same text, same rule — `./editor.js`'s `splice_selection`
	 * — the only difference is where the caret lives, and the answer lands as
	 * a real edit (`./type_edit.js`) so the emoji is one undo step above the
	 * words and the person's own Ctrl+Z still works.
	 */
	function editor_typeout(value, { embed = false } = {}) {
		if (!may_write) return;
		if (typeof value !== "string") return;
		if (!raw)
			return embed ? field_editor?.typeout_body(value) : field_editor?.typeout(value);
		const [v, selection] = get_editor();
		const [next, caret] = splice_selection(v, selection, value);
		type_edit(editor, next, caret);
	}
	/** The open door's selection — what a media insert may replace */
	function open_selection() {
		// The field door's is the *body's* selection, and stays the body's: a
		// `/kurji/<id>` route is body syntax, and the title's selection must not
		// mint one (`FieldEditor.body_selection`).
		if (!raw) return field_editor?.body_selection();
		const [, selection] = get_editor();
		return selection;
	}
	function add_media_from_selected(items, facts = []) {
		const selection = open_selection();
		// If only 1 file selected, and there is a textarea selection, then replace with path, instead of markdown images :)
		// This one types a *url* into the note, not the `(media/<id>)` embed
		// syntax the branch below writes — so it is a route living in note
		// content, and it moved with the rename (K5). Notes written before
		// then hold `/media/<id>` and no longer resolve.
		if (items.length === 1 && selection && selection[1] > selection[0]) {
			editor_typeout(`/kurji/${items[0].id}`, { embed: true });
		} else {
			// What each file *becomes* is one rule, not a ternary here:
			// `comps/insert.js`'s `insert_body`, which the file's own name,
			// byte length and (when readable) words complete. A pdf, an svg
			// or an mp3 no longer lands as the bare id it cannot be read from.
			editor_typeout(
				items.map((item, i) => insert_body(item, facts[i])).join("\n"),
				{ embed: true },
			);
		}
	}
	/**
	 * One file's facts for `comps/insert.js`: the name and byte length the
	 * record carries, and — only for a file small enough to fit the budget,
	 * since a larger one can only ever be the named link — its decoded words.
	 * An unreadable file says nothing; the rule's link stands.
	 */	async function file_facts(file) {
		const bytes = Number(file?.size);
		const facts = {
			name: String(file?.name ?? ""),
			bytes: Number.isFinite(bytes) ? bytes : 0,
		};
		if (facts.bytes <= INSERT_BUDGET.bytes && typeof file?.text === "function")
			try {
				facts.text = await file.text();
			} catch {
				/* unreadable: the named link stands */
			}
		return facts;
	}

	function add_media_from_files(files) {
		if (!files?.length) {
			notifications.add("No files selected");
			return Promise.resolve([]);
		}
		// **One file takes the batch road too** — there is no single-file upload
		// (owner, 2026-10-06: *lets get rid of that single upload path
		// completely so no-one can use it in the future or get confused by
		// it*). A batch of one is still a run: the card with its two lanes, the
		// progress the drop already had, and the box's own `X-Batch` — where the
		// single `post` this replaced showed nothing at all while a video
		// crossed and was converted.
		const landed = actions.media.post_many(files);
		return Promise.all([landed, Promise.all(files.map(file_facts))]).then(
			([items, facts]) => {
				// A batch lands its records in completion order and drops a
				// failure, so a position is not always the file's: pair by the
				// name the box kept, and fall back to the order it answered in.
				const by_name = new Map(facts.map((f) => [f.name, f]));
				add_media_from_selected(
					items,
					items.map((item, i) => by_name.get(item.name) ?? facts[i]),
				);
				// What landed, so the caller can ask whether *this* add's own file
				// did (its give-back in `land` below).
				return items;
			},
		);
	}
	let caretPos = 0;
	let showTableButton = false;

	function check_caret() {
		const newPos = editor.selectionStart;
		if (newPos !== caretPos) {
			// console.log("change to " + newPos);
			caretPos = newPos;
			// -- What we want ---
			// If line where crusor is at has '<table>' in it.
			// Then show the table button.
			let [first, second] = [newPos, newPos];
			const text = editor.value;
			// Go backwards to \n

			// This is to make sure when caret is on last newline,
			// that it actually finds the beggining of this line,
			// instead of getting stuck on it.
			if (first > 0) --first;

			while (text[first] != "\n" && first > 0) {
				--first;
			}

			// Go forwards to \n
			while (text[second] != "\n" && second < text.length - 1) {
				++second;
			}
			// Extract the line
			const line = text.substring(first, second);
			// Update showTableButton
			showTableButton = !!line.includes("<table>");
		}
	}
	/**
	 * The raw door's two key handlers. **The rules are `./keys.js`'s**, shared
	 * with the field editor's body, so a Tab, a wrapped selection or an Enter
	 * that continues a list does the same thing in either door; each handler
	 * only reads the control and lands the rule's answer through the editor's
	 * own pipeline (`./type_edit.js`). The answer is a real edit, so the
	 * browser fires `input` for it and the textarea's own `on:input` arms the
	 * debounced save — no hand-called save, and the person's undo survives
	 * the hack. `check_caret` keeps its own bindings: whether the `<table>`
	 * button is up is this door's UI, not a rule about the value.
	 */
	function keydown(e) {
		if (!may_write) return;
		if (e.key !== "Tab") return;
		const [v, selection] = get_editor(e);
		const [next, caret] = keys.tab(v, selection, { outdent: e.shiftKey });
		type_edit(e.target ?? editor, next, caret);
		e.preventDefault();
	}
	function keypress(e) {
		if (!may_write) return;
		const [v, selection] = get_editor(e);
		const call = keys.keypress(v, selection, e.key);
		if (!call) return;
		type_edit(e.target ?? editor, call[0], call[1]);
		e.preventDefault();
	}
	/**
	 * **The person's own chord** (`common/clipboard.js`'s `as_contents_key`):
	 * Ctrl (or ⌘) + Shift + V means *the words are contents*, whatever they
	 * measure. A `paste` event carries no modifiers, so the keys are watched
	 * here — the container's `keydown`/`keyup` below — and the next paste reads
	 * the flag, which is why every keystroke writes it (a press that is not the
	 * chord clears it, and so does any release).
	 */
	let as_contents = false;
	/** What the guard's substitution is *said* as (`land` answers whether the
	 *  record landed): filing the words as a link is otherwise
	 *  indistinguishable from a paste that did nothing. */
	const PASTED_AS_FILE =
		"Pasted as a file — Ctrl+Shift+V (⌘+Shift+V on a Mac) pastes the words as contents.";
	/**
	 * **A paste, through the one rule** (`common/clipboard.js`). The file-manager
	 * copy — a `text/uri-list` of paths, which `clipboardData.files` never
	 * carries — used to land in silence here; now files go to the upload door,
	 * a path list the shell can read goes the same way, words over the budget
	 * become a record first (and the substitution is said, with the chord that
	 * overrides it), words that fit are left to the browser's own
	 * paste, and a path a browser can only refuse is **said**. The rule answers
	 * `words` for anything that should just be typed, and a screen must not
	 * `preventDefault` those: the browser's paste is the paste.
	 */
	async function paste(e) {
		if (!may_write) return;
		const call = decide({
			clip: read_clipboard(e.clipboardData || window.clipboardData),
			budget: INSERT_BUDGET,
			can_read_paths: !!read_path,
			as_contents,
		});
		if (!call || call.action === "words") return;
		e.preventDefault();
		// The container catches a paste that bubbles out of either door's
		// control (`on:paste` below); the raw textarea's own binding sees
		// it first and stops it, so one paste is one insert, never two.
		e.stopPropagation?.();
		if (call.action === "insert") {
			const landed = await land(call);
			if (landed) notifications.add(PASTED_AS_FILE);
			return;
		}
		land(call);
	}
	/** The file over-the-guard words become (`common/clipboard.js`'s `PASTED`):
	 *  a `.txt` record whose own rendering, the words being over budget, is the
	 *  named link — where a spreadsheet too big for a note lands too. */
	const pasted_file = ({ text, file }) =>
		new File([text], file.name, { type: file.type });
	/** A pasted path list: **only a shell may read one** (`@stores/bridge`'s
	 *  `read_path`; a browser page has no such power, and the rule says so
	 *  instead), and what it refuses is the door's own sentence, said once —
	 *  the paths that did land still land. */
	async function add_media_from_paths(paths) {
		const { files, said } = await read_pasted(paths, read_path);
		if (said) notifications.addError(said);
		if (files.length) await add_media_from_files(files);
	}
	/** What a decision that is not `words` does — the paste's and the drop's
	 *  one road, so the two doors cannot drift apart. **Answers whether a
	 *  record landed** (the paste says the substitution out loud only when it
	 *  did; a refusal hands the words back, and then there is nothing to
	 *  explain). */
	async function land(call) {
		if (call.action === "say") return notifications.add(NOTICE[call.why]);
		if (call.action === "insert") {
			// **A refused record owes the words back** (`common/clipboard.js`'s own
			// sentence, kept by tavla's `lib/attach.js::give_back`). The door answers
			// with what *landed* (`@stores/media`'s `post_many` swallows a per-file
			// failure and resolves), so this add's own file — the one just made out
			// of the words — being absent is the refusal, and the words are the
			// person's, not the record's.
			const landed = await add_media_from_files([pasted_file(call)]);
			if (!landed?.length) {
				editor_typeout(call.text);
				return false;
			}
			return true;
		}
		if (call.paths.length) return add_media_from_paths(call.paths);
		return add_media_from_files(call.files);
	}
	function dragover(ev) {
		// Prevent default behavior (Prevent file from being opened)
		ev.preventDefault();
	}
	function drop(ev) {
		// Prevent default behavior (Prevent file from being opened) — before the
		// reader's own fence, so a note they may not write is not a navigation to
		// the file they dropped on it.
		ev.preventDefault();
		if (!may_write) return;
		// The same rule the paste asks (`paste` above). A drop's own
		// `DataTransfer` carries the files themselves, and a folder is not
		// walked here (it never was — a folder's structure is `drop_paths.js`'s,
		// kurji's). A dropped text is decided like a pasted one, except that the
		// drop's own default is always prevented: it is a navigation when the
		// thing dropped is a link, and an insertion nowhere near a caret.
		const call = decide({
			clip: read_clipboard(ev.dataTransfer),
			budget: INSERT_BUDGET,
			can_read_paths: !!read_path,
		});
		if (!call || call.action === "words") return;
		land(call);
	}
	// let showing_details = false;
	let showing_table = false;
	let showing_emojis = false;
	let showing_media = false;
	/**
	 * **The editor's own X is the way out of the editor, not of its layers.** It
	 * used to stand *above* whichever surface the editor pulled up — the
	 * pickers and the history panel — by a `z-index` (the double duty: a tap
	 * there put the layer away and left the note). It cannot any more: the
	 * house dialog is in the browser's top layer (`Modal.svelte`), which no
	 * number on this page can outbid — and that is the point of the move. So
	 * every embedded surface draws its own close (`History`'s ×, the pickers'
	 * own), and this X closes the note when nothing is over it. Escape still
	 * drops one layer at a time: the dialog takes its own `cancel` first, and
	 * `close`'s `all_off` is the keyboard's road out of the rest.
	 */
	let showing_history = false;
	/**
	 * Close every overlay the editor holds. Returns true if any was up —
	 * which is what `close` asks before it closes the *note*: Escape drops
	 * one layer, and the history panel is a layer.
	 */
	function all_off() {
		const any =
			showing_emojis || showing_media || showing_table || showing_history;
		showing_table = showing_emojis = showing_media = showing_history = false;
		return any;
	}

	// hide table on id change
	$: {
		if (_id) {
			all_off();
		}
	}
	$: {
		let _editor = editor;
		// **The focus is the touch question** (`is_touch$`), not the width: what
		// a desk loses by focusing is nothing, and what a finger loses is a
		// keyboard over the note it just opened (owner, 2026-10-06: *I actually
		// meant for this `$is_phone$` … to mean (is touch device, nothing
		// related to viewport size)*). A narrow desktop window is still a desk.
		if (_editor && !get(is_touch$)) {
			// _editor.selectionStart = 0;
			// _editor.selectionEnd = 0;
			_editor.focus();
		}
	}
</script>

<svelte:window
	on:focus={sync_front}
	on:blur={sync_front}
	on:keydown={(v) => {
		if (v.key == "Escape") {
			close();
			v.stopPropagation();
		}
	}}
/>
<svelte:document on:visibilitychange={sync_front} />

{#if open}
	<!-- The editor is the screen while it is open, so the machine takes a berth
	     (docs/ui/chrome.md) instead of sitting on the first line you type. It does
	     *not* go away: this is where the autosave lands, and the tick that
	     reports it is the one thing the machine is for. The house default berth
	     until somebody picks this surface's own bare corner. The berth and the
	     box both wait for the note's own message (the gate above) — and
	     `{#key _id}` is what keeps either from outliving the note. -->
	{#if _id}
		<Takeover />
	{/if}
	{#key _id}
	<!-- **the container is the editor's paste/drop/key surface**: its handlers are
	     the whole note (a drop anywhere lands the media, Escape anywhere closes),
	     and the interactive element is the textarea it wraps. The house's own
	     suppression, not a role on a box that has no semantics of its own. -->
	<!-- svelte-ignore a11y-no-static-element-interactions -->
	<div
		class="container"
		class:previewing={showing_preview}
		style:display={!_id ? "none" : "initial"}
		on:dragover={dragover}
		on:drop={drop}
		on:paste={paste}
		on:keydown={(v) => {
			as_contents = as_contents_key(v);
			if (v.key == "Escape") {
				close();
				v.stopPropagation();
			}
		}}
		on:keyup={(v) => (as_contents = as_contents_key(v))}
	>
		<div class="edit">
			{#if raw}
				<textarea
					class={`textarea${may_write ? "" : " locked"}`}
					spellcheck="false"
					autocapitalize="off"
					autocorrect="off"
					readonly={!may_write}
					on:keydown={keydown}
					on:keypress={keypress}
					on:paste={paste}
					bind:this={editor}
					on:input={(e) => {
						update_value_debounce(e.target.value);
					}}
					on:keypress={check_caret}
					on:mousedown={check_caret}
					on:touchstart={check_caret}
					on:input={check_caret}
					on:paste={check_caret}
					on:cut={check_caret}
					on:mousemove={check_caret}
					on:select={check_caret}
					on:selectstart={check_caret}
				/>
			{:else}
				<FieldEditor bind:this={field_editor} id={_id} {seed} bind:fields />
			{/if}
			<!-- **Only where it can be turned off again.** `showing_details` is a
			     device setting (`local_settings$`) and its only door is the raw
			     editor's own action row (`toggle_details`, below) — so the field
			     editor would show a panel it cannot put away (owner, 2026-10-06:
			     *if its the field editor (don't show the details if the raw editor
			     view turned those on) bc the field editor has no way to turn them
			     off*). A panel a level can open and not close is not a panel. -->
			{#if $local_settings$?.showing_details && raw}
				<div class="details">
					<ChunkDetails id={_id} />
				</div>
			{/if}

			<div class="side-actions">
				{#if raw && showTableButton}
					<button class="action icon" title="Edit Table" on:click={copy_id}>
						<svg fill="currentColor" viewBox="0 0 16 16">
							<path
								d="M14 14V4.5L9.5 0H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2zM9.5 3A1.5 1.5 0 0 0 11 4.5h2V9H3V2a1 1 0 0 1 1-1h5.5v2zM3 12v-2h2v2H3zm0 1h2v2H4a1 1 0 0 1-1-1v-1zm3 2v-2h3v2H6zm4 0v-2h3v1a1 1 0 0 1-1 1h-2zm3-3h-3v-2h3v2zm-7 0v-2h3v2H6z"
							/>
						</svg>
					</button>
				{/if}
				<!-- **Emoji and media are the two writing doors this column keeps
				     for both editors** — `editor_typeout` asks whichever door is
				     open (the textarea's caret, the field the writer is in for the
				     emoji, the body for a media `embed`) — and they are **absent for
				     a reader** (`may_write`): an emoji or an embed is a note edit,
				     and the screen does not offer a write the box would refuse. -->
				{#if may_write}
					<button
						class="action icon"
						title="Insert Emoji"
						on:click={() => {
							showing_emojis = !showing_emojis;
						}}
					>
						<svg fill="currentColor" viewBox="0 0 16 16">
							<path
								d="M8 15A7 7 0 1 1 8 1a7 7 0 0 1 0 14zm0 1A8 8 0 1 0 8 0a8 8 0 0 0 0 16z"
							/>
							<path
								d="M4.285 9.567a.5.5 0 0 1 .683.183A3.498 3.498 0 0 0 8 11.5a3.498 3.498 0 0 0 3.032-1.75.5.5 0 1 1 .866.5A4.498 4.498 0 0 1 8 12.5a4.498 4.498 0 0 1-3.898-2.25.5.5 0 0 1 .183-.683zM7 6.5C7 7.328 6.552 8 6 8s-1-.672-1-1.5S5.448 5 6 5s1 .672 1 1.5zm4 0c0 .828-.448 1.5-1 1.5s-1-.672-1-1.5S9.448 5 10 5s1 .672 1 1.5z"
							/>
						</svg>
					</button>
					<button
						class="action icon"
						title="Insert media"
						on:click={() => {
							showing_media = !showing_media;
						}}
					>
						<svg fill="currentColor" viewBox="0 0 16 16">
							<path
								d="M8 15A7 7 0 1 1 8 1a7 7 0 0 1 0 14m0 1A8 8 0 1 0 8 0a8 8 0 0 0 0 16"
							/>
							<path
								d="M10 8a2 2 0 1 1-4 0 2 2 0 0 1 4 0M8 4a4 4 0 0 0-4 4 .5.5 0 0 1-1 0 5 5 0 0 1 5-5 .5.5 0 0 1 0 1m4.5 3.5a.5.5 0 0 1 .5.5 5 5 0 0 1-5 5 .5.5 0 0 1 0-1 4 4 0 0 0 4-4 .5.5 0 0 1 .5-.5"
							/>
						</svg>
					</button>
				{/if}
				<!-- **The block's own furniture is the raw door's.** The details
				     card says what the block says — the owner, the stamps, the faces
				     — and `Copy Id` copies the claim; a reader of the note never sees
				     the block (`docs/notes.md`, "The touch editor"). The card goes
				     with its toggle, because a pane with no button to turn it off is
				     a pane nobody can close. -->
				{#if raw}
					<button
						class="action icon"
						title="Toggle Details"
						on:click={() =>
							($local_settings$.showing_details =
								!$local_settings$.showing_details)}
					>
						<svg fill="currentColor" viewBox="0 0 16 16">
							<path
								d="M6.646 5.646a.5.5 0 1 1 .708.708L5.707 8l1.647 1.646a.5.5 0 0 1-.708.708l-2-2a.5.5 0 0 1 0-.708l2-2zm2.708 0a.5.5 0 1 0-.708.708L10.293 8 8.646 9.646a.5.5 0 0 0 .708.708l2-2a.5.5 0 0 0 0-.708l-2-2z"
							/>
							<path
								d="M2 2a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V2zm10-1H4a1 1 0 0 0-1 1v12a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1V2a1 1 0 0 0-1-1z"
							/>
						</svg>
					</button>
					<button class="action icon" title="Copy Id" on:click={copy_id}>
						<svg fill="currentColor" viewBox="0 0 16 16">
							<path
								d="M4 1.5H3a2 2 0 0 0-2 2V14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V3.5a2 2 0 0 0-2-2h-1v1h1a1 1 0 0 1 1 1V14a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V3.5a1 1 0 0 1 1-1h1v-1z"
							/>
							<path
								d="M9.5 1a.5.5 0 0 1 .5.5v1a.5.5 0 0 1-.5.5h-3a.5.5 0 0 1-.5-.5v-1a.5.5 0 0 1 .5-.5h3zm-3-1A1.5 1.5 0 0 0 5 1.5v1A1.5 1.5 0 0 0 6.5 4h3A1.5 1.5 0 0 0 11 2.5v-1A1.5 1.5 0 0 0 9.5 0h-3z"
							/>
						</svg>
					</button>
				{/if}
				<!-- **The note's own cast press** (`docs/vidni.md` §7.12, §7.13): one
				     square door among the others, binding *this* note — record, its own
				     kind, and the title a wall draws. The owner's note about the white
				     pill among square icons is why it is an `.action.icon` and not a
				     word. -->
				{#if _id}
					<button
						class="action icon"
						title={`Cast the note on the screen — it ${note_deed.said}`}
						data-cast-page
						data-cast-record={_id}
						data-cast-kind={NOTE}
						data-cast-title={preview_title ?? seed?.title ?? ""}
						data-cast-act={note_deed.act}
						data-cast-said={note_deed.said}
						disabled={!$door$}
						on:click={() =>
							ask_cast({ record: _id, kind: NOTE, title: preview_title ?? seed?.title ?? "" })}
					>
						<svg
							fill="none"
							stroke="currentColor"
							stroke-width="1.8"
							stroke-linecap="round"
							stroke-linejoin="round"
							viewBox="0 0 24 24"
						>
							<path d="M3 5h18v12H3zM8 21h8" />
							<path d="M9 9.5 12 12l-3 2.5" />
						</svg>
					</button>
				{/if}
				<!-- **Not the raw door's, and not a route.** The note's steps back,
				     opened as a panel over this column (`open_history`): a button
				     here may never take the writer out of the note. -->
				<button class="action icon" title="History" on:click={open_history}>
					<svg fill="currentColor" viewBox="0 0 16 16">
						<path
							fill-rule="evenodd"
							d="M8 3a5 5 0 1 1-4.546 2.914.5.5 0 0 0-.908-.417A6 6 0 1 0 8 2v1z"
						/>
						<path
							d="M8 4.466V.534a.25.25 0 0 0-.41-.192L5.23 2.308a.25.25 0 0 0 0 .384l2.36 1.966A.25.25 0 0 0 8 4.466z"
						/>
					</svg>
				</button>
			</div>
		</div>

		<div class="preview-c" class:showing_preview>
			<div class="preview">
				<!-- **A picture or a sound in this body is drawn by the house's strip,
				     and nothing more** (`docs/vidni.md` §7.12): a note body gets no act
				     of its own — the note's editor carries the one press, and the strip is
				     a transport. Handed in, never imported (`@utils/media_html`'s rule) —
				     the served guest page dresses the same body the same way. -->
				<div
					class="page"
					use:diagrams
					use:resolve_links={Resolve}
					use:media_html={Player}
				>
					<!-- The heading is the title *field* in both doors — line 1's
					     words, set as prose rather than read out of the text. -->
					{#if preview_title}<h1>{preview_title}</h1>{/if}
					{@html preview_html}
				</div>
			</div>
			<div class="side-actions">
				<button
					class="action share icon"
					title="Copy Static Page Link"
					on:click={share_static}
				>
					<svg fill="currentColor" viewBox="0 0 16 16">
						<path
							fill-rule="evenodd"
							d="M14 4.5V11h-1V4.5h-2A1.5 1.5 0 0 1 9.5 3V1H4a1 1 0 0 0-1 1v9H2V2a2 2 0 0 1 2-2h5.5L14 4.5Zm-9.736 7.35v3.999h-.791v-1.714H1.79v1.714H1V11.85h.791v1.626h1.682V11.85h.79Zm2.251.662v3.337h-.794v-3.337H4.588v-.662h3.064v.662H6.515Zm2.176 3.337v-2.66h.038l.952 2.159h.516l.946-2.16h.038v2.661h.715V11.85h-.8l-1.14 2.596H9.93L8.79 11.85h-.805v3.999h.706Zm4.71-.674h1.696v.674H12.61V11.85h.79v3.325Z"
						/>
					</svg>
				</button>
			</div>
		</div>

		{#if showing_history && _id}
			<!-- The steps back, in the house dialog: a finger gets the screen
			     (`Modal`'s `full`), a desk a plate hung off the left edge over the
			     wash — and the note stays open behind it, with its editor's words and
			     its editor's timer (`open_history`). `History` is the same component
			     `/history/:id` mounts — `embedded` is the difference: no arrow of its
			     own and no "Open the note", and an × of its own, because the
			     editor's X stands *under* the browser's top layer and cannot be the
			     way out of it (`Modal.svelte`). The pose is the pointer's
			     (`is_touch$`), never the width. -->
			<Modal
				full={$is_touch$}
				left={!$is_touch$}
				on_close={() => (showing_history = false)}
			>
				<History id={_id} embedded on_close={() => (showing_history = false)} />
			</Modal>
		{/if}

		{#if !id}
			<button class="close icon" title="Close" on:click={close}>
				<svg fill="currentColor" viewBox="0 0 16 16">
					<path
						d="M2.146 2.854a.5.5 0 1 1 .708-.708L8 7.293l5.146-5.147a.5.5 0 0 1 .708.708L8.707 8l5.147 5.146a.5.5 0 0 1-.708.708L8 8.707l-5.146 5.147a.5.5 0 0 1-.708-.708L7.293 8 2.146 2.854Z"
					/>
				</svg>
			</button>
		{/if}

		<!-- The eye is the pane's own control and it is offered on every screen
		     (`explicit_preview`): it used to live behind `{#if $is_phone$}`
		     because a desktop could not turn the pane off — the width decided.
		     Off a phone it sits in the edit column's bottom corner, which is
		     where the pane's edge is when the pane is up. -->
		<button
			class="preview-btn icon"
			title="Preview"
			on:click={() =>
				($local_settings$.explicit_preview = !$local_settings$.explicit_preview)}
		>
			{#if showing_preview}
				<svg fill="currentColor" viewBox="0 0 16 16">
					<path
						d="M5 4a.5.5 0 0 0 0 1h6a.5.5 0 0 0 0-1H5zm-.5 2.5A.5.5 0 0 1 5 6h6a.5.5 0 0 1 0 1H5a.5.5 0 0 1-.5-.5zM5 8a.5.5 0 0 0 0 1h6a.5.5 0 0 0 0-1H5zm0 2a.5.5 0 0 0 0 1h3a.5.5 0 0 0 0-1H5z"
					/>
					<path
						d="M2 2a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V2zm10-1H4a1 1 0 0 0-1 1v12a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1V2a1 1 0 0 0-1-1z"
					/>
				</svg>
			{:else}
				<svg fill="currentColor" viewBox="0 0 16 16">
					<path
						d="M14 7.5a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0ZM2.5 6a.5.5 0 0 0 0 1h4a.5.5 0 0 0 0-1h-4Zm0 2a.5.5 0 0 0 0 1h4a.5.5 0 0 0 0-1h-4Z"
					/>
					<path
						d="M0 6a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2 1 1 0 0 1-1 1h-1a1 1 0 0 1-1-1H5a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1 2 2 0 0 1-2-2V6Zm2-1a1 1 0 0 0-1 1v3a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V6a1 1 0 0 0-1-1H2Z"
					/>
				</svg>
			{/if}
		</button>
		<!-- The pickers are surfaces of their own (`common/comps/Emojis.svelte`,
		     `comps/MediaPicker.svelte`): each opens over whichever column is in
		     front — the field editor a phone sees gets them without an anchor of
		     its own — and neither is placed by a rule of this sheet. -->
		{#if showing_emojis}
				<Emojis
					on_emoji_selected={(emoji) => {
						editor_typeout(emoji);
						showing_emojis = false;
					}}
					on_close={() => (showing_emojis = false)}
				/>
		{/if}
		{#if showing_table}
			<div>
				<TableHtml />
			</div>
		{/if}
		{#if showing_media}
			<!-- **The media picker is a component of its own now**
			     (`comps/MediaPicker.svelte`): it owns its listing, its search, its
			     selection and its pose, and the editor keeps the one road into a
			     note — the chosen records through `add_media_from_selected`. The
			     picker's own Upload is the **library's** door (`@stores/media`'s
			     `post_many`): a batch lands as tiles to pick, never as note text
			     typed in behind the person's back. -->
			<MediaPicker
				on_insert={(items) => {
					add_media_from_selected(items);
					showing_media = false;
				}}
				on_close={() => (showing_media = false)}
			/>
		{/if}
	</div>
	{/key}
{/if}

<!-- <div></div> -->
<style>
	.container {
		position: fixed;
		top: -2px;
		left: -2px;
		height: calc(100% + 4px);
		width: 100%;
		z-index: 2;
		overflow-y: visible;
	}
	.textarea {
		font-family: MonaspaceKrypton, monospace;
	}

	.edit,
	.preview-c {
		background: var(--background-body);
		position: absolute;
		top: 0;
		left: 0;
		height: 100%;
		width: 100%;
	}

	.preview-c {
		display: none;
		border-left: 1px solid black;
	}
	.preview-c.showing_preview {
		display: initial;
	}
	.preview {
		padding-inline: 1em;
	}
	.textarea,
	.preview {
		position: absolute;
		top: 0;
		left: 0;
		width: 100%;
		height: 100%;
		background: none;
		resize: none;
		border-radius: 0;

		overflow-y: auto;
		overscroll-behavior: contain;
		padding-bottom: 30em;
	}
	.textarea:focus {
		box-shadow: none;
	}
	/* **A reader's raw door says so too** (owner, 2026-10-06: *not just the field
	   editor but the raw editor as well*): muted words, and an edge — water.css
	   gives a `textarea` no border at all, so the hairline appears only while
	   the control is locked, and `border-box` keeps it inside the column so
	   nothing moves by the two pixels it is drawn in. The colour is the theme's
	   (`optics/styles/index.css`'s `--border-muted`), the same sign the field
	   door's title and body wear. */
	.textarea.locked {
		box-sizing: border-box;
		border: 1px solid var(--border-muted);
		color: var(--text-muted);
	}

	.close,
	.preview-btn {
		position: absolute;
		margin: 0;
		width: var(--button-icon-size);
		height: var(--button-icon-size);
	}
	.close {
		top: 0;
		right: 0;
		border-radius: 0 0 0 24px;
	}
	/* **A finger's X is the editor's own again.** On a coarse pointer the
	   pickers *are* the screen (`Modal`'s `full`) and sit in the browser's top
	   layer, so nothing here can stand over them any more — each one draws its
	   own ×, and its own component says which. */
	.preview-btn {
		right: 0;
		bottom: 0;
		border-radius: 24px 0 0 0;
	}

	@media (min-width: 768px) {
		/* The editor keeps the whole column until the pane is asked for: with
		   `explicit_preview` off, a wide screen is one column, not a half
		   column with the other half blank. */
		.container.previewing .edit,
		.preview-c {
			width: 50%;
		}
		.preview-c {
			left: 50%;
		}
	}

	.details {
		/* pointer-events: none; */
		position: absolute;
		top: 92px;
		right: 0;
		width: 10em;
		border-radius: 12px 0 0 12px;
		background: var(--background);
		border: 1px solid var(--background-transparent);
		border-right: none;
	}

	/* To disable blurring on slow mobile devices */
	@media (hover: hover) and (pointer: fine) {
		@supports (backdrop-filter: blur(5px)) {
			.preview-c,
			.edit,
			.details {
				background: var(--background-transparent);
				backdrop-filter: blur(8px);
			}
			.details {
				background: var(--background-transparent-2);
			}
		}
	}
</style>
