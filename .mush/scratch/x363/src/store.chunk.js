/**
 * **The harness's fake chunk store** — `apps/chunk/store.js`, replaced in the
 * tree copy only. `pages/Edit.svelte` reads `db`, `local_settings$`,
 * `editing_id$`, `draft$`, `is_touch$`, `actions`, `marks` and
 * `draft_answered`; `pages/History.svelte` reads `actions`, `db` and
 * `editing_id$`. Nothing else of the real store's wire is in this harness's
 * way: there is no socket, no snapshot cache and no device settings file.
 *
 * Two things are kept **honest**, because the measurements are written against
 * them:
 *
 * 1. `is_touch$` is the real store's own shape, byte for byte
 *    (`apps/chunk/store.js`'s `store.is_touch$`): one `matchMedia("(hover: none)
 *    and (pointer: coarse)")` and its `change` event. That media query *is* the
 *    axis the owner's change reads (`Edit.svelte`'s `editor_close`), so the
 *    harness must not answer it any other way.
 * 2. the values the editor opens on are the ones `pages/edit_preview.test.js`
 *    uses (`VIEW`, `VALUE`, `DRAFT`, `ID`), so the fixture note is the same
 *    note the repo's own DOM lane renders.
 *
 * The subscriptions answer **synchronously**, the way the test double does:
 * a socket would answer a tick later, and the shoot waits a beat after every
 * open anyway. `db.send`/`send_promise` are the shape the editor calls and
 * resolve to nothing — there is no box here to write to.
 */
import { writable, get } from "svelte/store"

// ── the note the editor opens on (edit_preview.test.js's own world) ──────
const ID = "riguh_habuf"
/** The note as the box holds it: the block is real, and a reader never sees it */
const VALUE =
	"# Trip\n\nPack socks\n\nid: tikat_furim\nparents: nivid_barop\nshare: public read\n"
/** The same note as the box's view carries it: fields, block stripped */
const VIEW = {
	id: ID,
	props: { title: "Trip", parents: ["nivid_barop"] },
	body: "Pack socks\n",
	value_hash: "8811",
	owner: "john",
}
/** What a create opened the editor on (`store.js`'s `actions.chunks.new`) */
const DRAFT = { id: ID, fields: { title: "Trip", body: "Pack socks", parents: ["nivid_barop"] } }

/** The three steps back `History.svelte` renders, newest first. */
const STEPS = [
	{ n: 0, at: Math.floor(Date.now() / 1000) - 90, by: "nina", title: "Trip", bytes: 44, modified: 1 },
	{ n: 1, at: Math.floor(Date.now() / 1000) - 900, by: "john", title: "Trip", bytes: 31, modified: 2 },
	{ n: 2, at: Math.floor(Date.now() / 1000) - 7200, by: "john", title: "Trip notes", bytes: 18, modified: 3 },
]
/** One step's text, by `n` — `GET /chunk/history/{id}/{n}`'s answer */
const STEP_TEXT = {
	0: "# Trip\n\nPack socks\n",
	1: "# Trip\n",
	2: "# Trip notes\n",
}

globalThis.__edit_world = { id: ID, view: VIEW, value: VALUE, steps: STEPS, step_text: STEP_TEXT }

// ── a finger, never a width (the real store's own words) ────────────────
const touch_q = globalThis.matchMedia?.("(hover: none) and (pointer: coarse)")
const touch = writable(!!touch_q?.matches)
touch_q?.addEventListener?.("change", (e) => touch.set(e.matches))
export const is_touch$ = { subscribe: touch.subscribe }

/** The device's door and pane. `raw_editor` is on — the field editor is the
 *  one child this harness stubs and never mounts, and no measurement here is
 *  about it. The preview pane stays off so the desk is one column. */
export const local_settings$ = writable({
	raw_editor: true,
	explicit_preview: false,
	showing_details: false,
})

export const editing_id$ = writable(undefined)
export const draft$ = writable(undefined)

export const draft_answered = (id) => {
	if (get(draft$)?.id === id) draft$.set(undefined)
}

// ── the wire, reduced to the resources this page reads ──────────────────
const ANSWERS = new Map([
	[`chunks/${ID}`, VIEW],
	[`chunks/${ID}/value`, VALUE],
	[`chunks/${ID}/history`, STEPS],
	["views/trash", []],
	["views/notes", []],
])

export const db = {
	subscribeTo(resource, options = {}) {
		return {
			subscribe(run) {
				run(ANSWERS.has(resource) ? ANSWERS.get(resource) : options?.init_with)
				return () => {}
			},
		}
	},
	subscribeToUser() {
		return {
			subscribe(run) {
				run({ user: "john" })
				return () => {}
			},
		}
	},
	/** No box to write to: the call is answered, and nothing changes. */
	send() {},
	send_promise() {
		return Promise.resolve(["ok"])
	},
	maybe_request_views() {},
	maybe_request_update() {},
	status: 0,
}

export const actions = {
	chunks: {
		search: () => Promise.resolve([]),
		new() {},
		restore: () => Promise.resolve(),
	},
	media: { post_many: () => Promise.resolve([]) },
}

export const marks = { mark() {}, flush() {} }

export default {
	db,
	local_settings$,
	editing_id$,
	draft$,
	is_touch$,
	actions,
	draft_answered,
	marks,
}

// ── the note is open: the takeover door (`Edit` with no `id`) ───────────
editing_id$.set(ID)
draft$.set(DRAFT)
