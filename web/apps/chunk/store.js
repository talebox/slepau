/**
 * App specific store
 */
import { writable, derived, get } from "svelte/store"
import { fetchJson, fetchE } from "@utils/network"
import { back_with } from "../../common/stores/wire.js"
import { any_unread } from "@utils/news"
import { applyDiff } from "@utils/utils"
import { setStatus } from "@stores/status"
import { report } from "@stores/chrome"
import { SocketDB, is_ping } from "@stores/socket"
import { CHUNK } from "@stores/resources/chunk.ts"
import { make_socket, in_app, on_resume, pending$ } from "@stores/bridge"
import notifications from "@stores/notifications"
import media from "@stores/media"
import { SECONDS } from "/common/utils/utils"
import { restore_path } from "./pages/history.js"
import { is_transient } from "./pages/autosave.js"
import { still_queued } from "./pages/fields.js"
import { owed$, settle, with_owed } from "./owed.js"
import { create_marks } from "./read.js"

class ChunkDB extends SocketDB {
	constructor() {
		// Inside the Talebox shell the socket is the core's, over Tauri IPC:
		// writes land in the journal first and reads can be answered from the
		// cache. In a browser there is no bridge, `make_socket` is undefined,
		// and SocketDB uses the real WebSocket exactly as before. `carried`
		// says which of the two this is: the core never closes a socket it
		// carries, so a resume has no `on_open` to re-ask its reads, and
		// `on_resume` below is what does.
		super("/chunk/stream", make_socket, { carried: in_app })
		/**
		 * **A read is not news** (the owner's ask, 2026-09-28: *don't tick the
		 * gear for seen req/responses — the user didn't actually do anything other
		 * than open the chat*): `views/mark` — the member's own place and read
		 * rows — is the quiet resource, and the only ping a read sends
		 * (`slepau/chunk/src/ends.rs::read_post`, `mark_post`), so a note opened on
		 * one device clears the gear on the other without ringing either. The
		 * refetch is untouched and does the reaching: `on_message` re-asks **every
		 * held view** for this ping, which is how the rows that carry `unread`
		 * land.
		 *
		 * **And a screen's two rows are quiet too** (`docs/vidni.md` §7.1): a
		 * screen echoes its `stage` every two seconds while it plays, and a
		 * heartbeat that rang the machine's gear would be a room ticked at for
		 * standing still. A `cue` is a hand's act on a room, not news for a
		 * pocket — the hand that wrote it did it, and the hand that lost the
		 * screen reads it where it asked (`Cast.svelte`), not on its gear.
		 */
		this.quiet_resources = ["views/mark", "stage", "cue"]
	}

	/**
	 * **A read of a note answers with the queued patch laid over the view**
	 * (`view_with_patch`): an editor that opens a note whose edit is still
	 * waiting for a socket opens on that edit, not on the words the box last
	 * sent — which is what a save made from a stale read would silently
	 * replace, coalescing onto the same resource (`docs/offline.md`).
	 *
	 * Nothing queued, or nothing held to fold it over: the view is handed over
	 * exactly as it was.
	 *
	 * **A list view is handed over with this device's own words on it too**
	 * (`owed.js`): a card is a row of `views/well/<id>` or `views/notes`, and
	 * the socket is what repaints it — which is no repaint at all with no box,
	 * so the words the person just typed never reached the card. The fold is a
	 * store, not a snapshot: a save made *after* the row arrived is what the
	 * card repaints on, without a message from anywhere.
	 */
	subscribeTo(resource, opts) {
		const sub = super.subscribeTo(resource, opts)
		const id = view_id(resource)
		const held = id ? this.subs[resource] : undefined
		if (held) {
			held.set(view_with_patch(get(held), queued_patch(this.messages, id)))
			return sub
		}
		if (String(resource).startsWith("views")) return owed_view(sub)
		return sub
	}

	/**
	 * Request update for view subscribers with at least 1 listener
	 */
	maybe_request_views() {
		Object.entries(this.subs).forEach(([k, v]) => {
			if (k.startsWith("views")) this.maybe_request_update(k)
		})
	}
	on_message(text) {
		let m = super.on_message(text)

		if (m.resource && m.value && m.type != "Err") {
			// If it's a diff for a chunk
			// update the chunk's subscription by applying it
			// So views on everyone change when just sending them diffs
			if (m.resource.endsWith("/diff")) {
				const resource = m.resource.replace(/\/diff$/, "")
				const sub = this.subs[resource]

				if (resource.startsWith("chunks/")) {
					if (resource.endsWith("/value")) {
						sub?.update((v) => {
							if (!v) {
								// If v is null, another user gave us access
								// but we can't apply diff because we don't have base value yet.
								// Try requesting a value if anyone is listening.
								// maybe_request_update(resource)
								return v
							}
							let r = applyDiff(v, m.value)[0]
							return r
						})
					}
				}
			} else if (!m.id) {
				// A broadcast of a chunk's view (`chunks/<id>`, no id) means
				// a chunk's content or metadata moved — possibly another
				// client's edit, since our own write's view echo comes back
				// around too. The list views (notes, well, graph) are
				// server-computed and sorted by modified/etc, so re-request
				// any that have listeners rather than trying to merge the
				// Edit view into each list. `chunks/<id>/value` and
				// `/value/diff` are handled above / by the value sub; only
				// the bare `chunks/<id>` view qualifies.
				const parts = m.resource.split("/")
				if (parts[0] === "chunks" && parts.length === 2) {
					// **The box has named a version holding the words**, so the
					// local echo has done its job and the card is the box's again
					// (`owed.js`'s `settle` — it ignores a view that only names the
					// version of record, which is the core's own fold, not an
					// answer)
					settle(parts[1], m.value)
					this.maybe_request_views()
					// Every write is one more step back: an open history page
					// (`chunks/<id>/history`) re-lists on the note's broadcast
					this.maybe_request_update(CHUNK.history(parts[1]))
				}
			}
		}

		// Resource changes
		//
		// **A ping is a frame with no `value` at all, never one whose value is
		// falsy** (`@stores/socket::is_ping`). This test used to read `!m.value`,
		// and the shell asks for this device's own `cue/{device}` row on every
		// page (`@stores/screens::watch`) — a row the box answers with `null`
		// until a hand casts to this device. So the answer was read as news, and
		// news is a re-ask: 5 087 asks and 5 087 answers in two idle minutes on
		// the shell's home, 4 362 in two on a note's editor — a websocket
		// "going crazy" with nothing at all happening (measured 2026-11-25). An
		// idle page is quiet: a socket open and silent, or closed and silent,
		// never a page answering itself.
		if (is_ping(m)) {
			if (m.resource === CHUNK.chunks) {
				this.maybe_request_views()
			} else if (m.resource === CHUNK.view_mark) {
				// **The member's own read state moved** — their place, or a note
				// they opened, here or on another device
				// (`slepau/chunk/src/ends.rs::read_post`, `mark_post`). Every
				// `unread` this device draws is stale, so every held view is
				// re-asked: the same reach the `chunks` ping above has, and the
				// reason a read sends *this* ping alone — it is quiet
				// (`quiet_resources`), where `chunks` would ring the gear on the
				// very device whose hand did the reading.
				this.maybe_request_views()
			} else {
				// Any other bare ping is the box saying one held view moved, so
				// re-ask exactly that one.
				this.maybe_request_update(m.resource)
				// **A screen's row is news about the roster too** (`docs/vidni.md`
				// §7.1): the picker's *answer* is built from these rows, and a hand
				// drawing a screen it is not attached to holds the roster, never the
				// row. The box re-lists the roster for a **choice** — a name, an
				// `idle`, a `playing`, a bed's identity (`db/cue.rs::StageWrite::listed`)
				// — and for the beat's own bucket, so a write that only moved the
				// sample put nothing right on the hand: it kept the second it last
				// heard and counted on from it, while a play/pause (a choice) fixed
				// the card at once. A seek is exactly that write (the owner,
				// 2026-11-28: *“when the screen seeks without touching the pause/play
				// state the hand doesn't update to the new time and keeps the
				// deterministic clock”*). `stage` is held only where a room is drawn,
				// so a page with no cards asks for nothing.
				if (String(m.resource).startsWith("stage/")) this.maybe_request_update(CHUNK.stages)
			}
		}

		return m
	}
}

export const db = new ChunkDB()

/**
 * **The room's one door is backed here** (`common/stores/wire.js`) — the screen
 * store reads and writes `stage/{device}` through that small module instead of
 * importing this one, so a test can stand a fake box behind the room's two
 * halves and run a whole screen and a whole hand in one process. This is the
 * app's side of the bargain: **the module that owns the socket is the one that
 * says what is behind the door**, and every page that imports the room still
 * pulls this store (and its socket) in, exactly as it did when the room
 * imported `db` directly.
 */
back_with(db)

/**
 * A list view, folded over this device's own saved words (`owed.js`) — the
 * one place every card is made current, whether or not a socket is alive to
 * repaint it.
 */
const owed_view = (view) =>
	derived([view, owed$], ([value]) => with_owed(value))

/**
 * **Is this save still only a promise here?** — the one question a save asks
 * before it goes hunting for a version (`pages/fields.js`'s `still_queued`,
 * which is the rule; this is it wired to the two queues there are).
 *
 * In the app the journal holds the write and `pending$` is the shell's own
 * word for it (`app/src-tauri/src/core/mod.rs`'s `Shell::pending`, which is
 * what the grey check draws); in a browser nothing is pending and a save
 * that hasn't left waits in the socket's own queue (`db.messages`), while
 * `db.status` is the socket saying it is down.
 */
export const parked = (id) =>
	still_queued({
		id,
		pending: shell_queue,
		messages: db.messages,
		socket_down: db.status,
	})

/**
 * The shell's queue, kept warm for the length of this island's life: a save
 * asks it (`parked`), and a store nobody listens to never hears the shell —
 * a `get` on it would read the default and then start listening a turn too
 * late. It is the bridge's event listener, not a connection (the same kind of
 * thing `on_resume` below is), and a browser has no shell to hear from.
 */
let shell_queue
pending$.subscribe((v) => (shell_queue = v))

/**
 * The page came back after the shell froze it, and the shell's socket never
 * saw its wire die: ask every open read again (`SocketDB.refresh`, reached
 * through `wake`). The browser's own edge — `visibilitychange` and `focus` —
 * is the same call, inside the store; and where no shell hosts us this
 * subscribes to nothing (`on_resume`, stores/bridge.ts).
 */
on_resume(() => db.wake())

/**
 * The note id a **view** read names: `chunks/<id>`, the editor's read — and
 * nothing below it. A value, a patch, a diff and a list all name something
 * else, and are answered as themselves.
 */
export const view_id = (resource) => {
	const m = /^chunks\/([^/]+)$/.exec(String(resource ?? ""))
	return m ? m[1] : undefined
}

/** JSON, or nothing — a half-written message is not a reason to throw */
const parsed = (text) => {
	try {
		return JSON.parse(text)
	} catch {
		return undefined
	}
}

/**
 * **The patch this page still has queued for a note**, if any: a save that
 * hasn't gone out because the socket is down (`SocketDB.messages`), newest
 * last — and the newest is the member's latest intent, the one a drain
 * coalesces onto (`client/src/journal.rs::Log::push_at`).
 */
export const queued_patch = (messages, id) => {
	for (let i = messages?.length - 1; i >= 0; i--) {
		const m = parsed(messages[i]?.text)
		if (m?.resource !== CHUNK.patch(id)) continue
		const fields = parsed(m.value)
		if (fields && typeof fields === "object") return fields
	}
	return undefined
}

const same_parents = (a, b) =>
	Array.isArray(a) && a.length === b.length && b.every((v, i) => v === a[i])

/** One access pair, as a key a `Set` can compare: order is not a change */
const access_key = (entry) => `${entry?.user}\u0000${entry?.access}`

/** Access is a **set of pairs** — a re-order is not a change, a level is */
const same_access = (a, b) => {
	const A = new Set((Array.isArray(a) ? a : []).map(access_key))
	const B = new Set((Array.isArray(b) ? b : []).map(access_key))
	return A.size === B.size && [...A].every((key) => B.has(key))
}

/**
 * **A queued patch is what the editor reopens on** (`docs/offline.md`).
 *
 * A note's edit queues as a **patch** at `chunks/<id>/patch` while the editor
 * reads a **view** at `chunks/<id>`. Offline, the view is answered from what
 * the page holds while the queue holds the edit — so a read that answered
 * with the view alone would open the editor on pre-edit words, and a save
 * from there coalesces onto the same resource (`Log::push_at`, newest wins)
 * and silently replaces the queued edit. Folding the patch's fields over the
 * view's — title, body, parents and access — is what makes the reopen
 * honest.
 *
 * **The base stays the node's.** `value_hash` names the *version of record* —
 * what the next save is measured against — and the patch has not landed: a
 * hash of the patched text would name a version no note ever had, and every
 * save made from this view would be refused, or land as a phantom conflict
 * copy. Nothing else on the view is touched either: the id, the counts, the
 * ref, the shares and every prop nobody edited are the box's.
 *
 * A patch names all four fields, but they are optional on the wire: a field
 * it doesn't carry is the view's. And when there is nothing to fold, the
 * view itself comes back — a note with no queued patch is untouched.
 */
export const view_with_patch = (view, patch) => {
	if (!view || typeof view !== "object" || !patch) return view
	const props = { ...(view.props ?? {}) }
	let folded = false
	if (typeof patch.title === "string" && props.title !== patch.title) {
		props.title = patch.title
		folded = true
	}
	if (Array.isArray(patch.parents) && !same_parents(props.parents, patch.parents)) {
		props.parents = [...patch.parents]
		folded = true
	}
	if (Array.isArray(patch.access) && !same_access(props.access, patch.access)) {
		props.access = patch.access.map((entry) => ({ ...entry }))
		folded = true
	}
	const body = typeof patch.body === "string" && view.body !== patch.body
	if (!folded && !body) return view
	const out = { ...view, props }
	if (body) out.body = patch.body
	return out
}

/**
 * Conflict copies, watched app-wide — so a copy landing while you work
 * announces itself whatever view you're on. `maybe_request_views` refreshes
 * it on every `chunks` ping, like the other views.
 *
 * "App-wide" is the island's life, not the page's: `watch_conflicts` is
 * called by chunk's root and unsubscribes when it unmounts. It used to
 * subscribe here, at module scope, which is a subscriber that never leaves —
 * and since a socket is open exactly as long as something is watching (see
 * `@stores/socket`), that one line would have held chunk's connection open
 * on every page that so much as imports this module.
 */
export const conflicts$ = db.subscribeTo("views/conflicts")

let conflict_ids
export const watch_conflicts = () => conflicts$.subscribe((v) => {
	if (!Array.isArray(v)) return
	const ids = v.map((c) => c?.id)
	// The first payload is history, not news
	if (conflict_ids) {
		const landed = ids.filter((id) => !conflict_ids.includes(id))
		const copies = landed.length > 1 ? "copies" : "copy"
		if (landed.length)
			notifications.add({
				// A fixed id, so a second copy updates the badge instead of stacking
				id: "conflicts",
				value: `${landed.length} conflict ${copies} landed, nothing merged. Open Conflicts to resolve.`,
				timeout: 10000,
			})
	}
	conflict_ids = ids
})

// ── The news, and the member's own place (`docs/notes.md`) ──────────
/**
 * **The notes an island already holds, and which of them are new to the
 * member.**
 *
 * `notes$` is the box's notes listing — newest first, each row answering for
 * itself with the box's own `unread` (the per-note read the member's mark
 * leaves, `slepau/chunk/src/db/mark.rs`), exactly as tavla's `conversations`
 * rows do (`slepau/tavla/src/conversation/view.rs::unread`). `mark$` is the
 * member's **own mark** (`views/mark`), now `{place, reads}`: what the box has
 * taken, `reads` keyed by note, so a device that wrote a read elsewhere sees
 * it land — the box pings the member's own devices when their mark moves
 * (`ends.rs::mark_post`). Neither opens a connection on its own: a store
 * starts asking when something listens (`@stores/socket`), and the shell is the
 * listener that matters — home's gear imports `unread$` below and the whole of
 * "chunk has news" comes from the listing, never a second request and never a
 * local cache.
 */
export const notes$ = db.subscribeTo("views/notes", { init_with: [] })
/** `undefined` until the box answers; then `{place, reads}` — the member's own
 *  mark, kept for the surfaces that follow it (a ping re-asks it), not for
 *  judging a row: the row judges itself. */
export const mark$ = db.subscribeTo(CHUNK.view_mark, { init_with: undefined })
/**
 * **Has the member something new in chunk?** — the one reading home's gear and
 * the island's own surface take (`@utils/news::any_unread`). Every note row
 * answers for itself: reading a note is **opening it in front**
 * (`pages/Edit.svelte`, `read.js`), the box stores that read, and a listing's
 * `unread` is the box's answer. So listing a parent marks none of its children
 * and a bold parent is honest for as long as a note below it is new. A row with
 * no flag says nothing (a gear that bolds because a fetch failed is a gear that
 * lies). Cross-device clearing falls out of this and not a cache: reading a
 * note on the desktop writes the box's read, the box pings the member's own
 * devices (`ends.rs::mark_post`), and the phone re-asks the view and goes quiet
 * in the same breath.
 */
export const unread$ = derived(notes$, ($notes) => any_unread($notes))

/**
 * **Writing down that the member read one note** — the client half of the mark
 * (`docs/notes.md`, "What is new for me"). A `POST /chunk/read
 * {chunk, modified}` over the same door every write uses, `quiet` so a read
 * never ticks the gear (`@utils/network`: *the user didn't actually do anything
 * other than open the chat*). The scene that decides *when* rides the one page
 * where a note is open in front — `pages/Edit.svelte`, through `read.js`; this
 * is the one way out, and it is the path tavla's `/seen` already takes inside
 * the app (the bridge's `fetch`, `app/src/bridge.js`).
 */
export const marks = create_marks({
	post: ({ chunk, modified }) =>
		fetchJson("/chunk/read", { body: { chunk, modified }, quiet: true }),
})

let notification_id;

/**
 * A fresh 32-bit id in the node's own alphabet (`babab_dabab`), minted
 * here — same shape as `client::proto::mint_op`. Creates stay conflict-free
 * because a taken id is re-minted by whoever holds the journal.
 */
const QUINT_C = "bdfghjklmnprstvz"
const QUINT_V = "aiou"
const quint16 = (n) =>
	QUINT_C[(n >> 12) & 15] +
	QUINT_V[(n >> 10) & 3] +
	QUINT_C[(n >> 6) & 15] +
	QUINT_V[(n >> 4) & 3] +
	QUINT_C[n & 15]
const mint_id = () => {
	const b = new Uint16Array(2)
	crypto.getRandomValues(b)
	return `${quint16(b[0])}_${quint16(b[1])}`
}

export const actions = {

	chunks: {
		// **Nothing is said about a delete** (the owner, 2026-10-08: *if a user
		// wants to restore what he deleted he can do so from the trash, we don't
		// need this thrown in their face every time*): the row leaves the page
		// and `/trash` is the durable road back, with Restore on every row.
		del: (v) => setStatus(fetchJson("/chunk/chunks", { body: v, method: "DELETE" })),
		// Step `n` back on a note becomes its newest version — a deleted
		// note's step 0 is the delete, and restoring it brings the note back
		// under its old id (`pages/history.js`). The lists re-ask on the
		// server's `chunks` ping; the ask here covers a socket that missed it.
		restore: (id, n = 0) =>
			setStatus(fetchE(restore_path(id, n), { method: "POST" })).then((r) => {
				db.maybe_request_views()
				return r
			}),
		// `quiet`: a POST because it carries a body, but a *read* — nothing was
		// saved, so the chrome's gear must not visit on every search.
		search: (term) =>
			setStatus(
				fetchJson("/chunk/search", {
					body: term,
					quiet: true,
					headers: { "content-type": "text/plain" },
				}).then(async (v) => {
					const rows = await v.json()
					// **A cached answer says it is cached.** With no box to ask, the
					// core walks the mirror and marks the reply `x-talebox-cached`
					// (`http.rs::local_search`); drop the header and a row from here
					// reads as the box's own index. The marker rides each row to the
					// overlay's source (`search_rows.js`), which also gives the row
					// the words the fallback does carry.
					if (v.headers.get("x-talebox-cached") !== "1" || !Array.isArray(rows))
						return rows
					return rows.map((row) => ({ ...row, cached: true }))
				}),
			),
		/**
		 * **A create is a field patch** (`docs/notes.md`, "Writes are
		 * field-shaped"): a freshly minted id in the path, the fields in the
		 * value, and no base — which is exactly how chunk knows a birth
		 * (`dbchunk::Patch::apply`). The box assembles the note, so the claim,
		 * the block's ordering and everything nobody typed are written where
		 * the bytes are, never here.
		 *
		 * Both doors speak it. In the app this is a journaled socket write under
		 * the client-minted id — an airplane-mode note is a note
		 * (`docs/offline.md`) — and the browser takes the same write, because
		 * the HTTP door's create is a whole value and the web does not assemble
		 * those.
		 *
		 * The set of notes can't know the note until it lands, so the fields the
		 * create was made with ride `draft$`, and `editing_id$` names it **now**:
		 * the editor opens on those fields at once, and the view replaces them
		 * when the box answers. The reply is the box catching up, not the note
		 * beginning (`docs/offline.md`, "Creates — client-minted, journaled");
		 * waiting for it first is what made a create against a box the socket
		 * can't reach do nothing at all (audit C4).
		 */
		new: ({ title = "New Chunk", body = "", parents = [], access = [] } = {}) => {
			const id = mint_id()
			draft$.set({ id, fields: { title, body, parents, access } })
			editing_id$.set(id)
			return setStatus(
				report(
					db.send_promise({
						resource: CHUNK.patch(id),
						value: JSON.stringify({ title, body, parents }),
					}),
				).then(
					() => {
						db.maybe_request_views()
						return id
					},
					([e]) => {
						// **The words stay.** The editor is already open on them, and a
						// rejection is no licence to destroy them (`pages/autosave.js`'s
						// rule, one door over): a give-up may still land, and the field
						// editor's own save is the retry — a patch with no base is a
						// birth. A refusal means this note was not made, and the card
						// says which of the two it was.
						notifications.addError({
							id: "create",
							value: is_transient(e)
								? `Not saved — ${e ?? "the box said no"}`
								: `Couldn't make the note — ${e ?? "the box said no"}`,
						})
						return Promise.reject(e ?? "Couldn't make the note")
					},
				)
			)
		},
	},
	media: {
		...media,
		post_many: (...v) => media.post_many(...v).then(v => { db.maybe_request_views(); return v })
	},
}

class UserData {
	user_photos = {}
	photo_requests = {}
	expiration = 0

	new_exp() {
		return Date.now() / 1000 + SECONDS.d * 7 /** 1 week */
	}

	constructor() {
		try {
			const _userd = localStorage.getItem("user_data")
			const { expiration, user_photos } = JSON.parse(_userd);

			// Reset if expired
			if (expiration < Date.now() / 1000) {
				this.expiration = this.new_exp();
			} else {
				this.expiration = expiration;
				this.user_photos = user_photos;
			}
		} catch {
			this.expiration = this.new_exp();
			this.save()
		}

	}

	save() {
		// A webview may withhold storage — losing a cached photo is fine,
		// throwing mid-save is not.
		try {
			localStorage.setItem("user_data", JSON.stringify({ user_photos: this.user_photos, expiration: this.expiration }))
		} catch { }
	}
	/**
	 * Maps an array of users, to an array of user_photos
	 * Or triggers the fetch of user photos that haven't been fetched before
	 */
	get_photos(users) {
		return users.map(user => {
			if (!user || typeof user !== "string") return { user, photo: undefined }
			if (!this.user_photos[user] && !this.photo_requests[user]) {
				this.photo_requests[user] = fetchE(`/auth/user/${user}/photo`)
					.then(v => v.text())
					.then(v => {
						this.user_photos[user] = v
						this.save()
					})
					.catch(() => { })
			}
			return { user, photo: this.user_photos[user] }
		})
	}
}

export const user_data = new UserData();

export const editing_id$ = writable()

/**
 * The fields a create opened on, `{id, fields}`, until the box answers with
 * the note's view (`actions.chunks.new`, `comps/FieldEditor.svelte`). It is
 * what makes "the create opens in the editor immediately" true without the
 * web assembling a value: a field client opens on *fields*, which it has.
 */
export const draft$ = writable(undefined)

/**
 * **A draft retires when the box has answered.** The note's own view has
 * landed (`comps/FieldEditor.svelte`), so the fields the create opened on are
 * not a promise any more — and a seed left standing is precisely what kept a
 * note that opened empty empty for the page's life (the 2026-09-23 audit,
 * CH-1/CH-5: the editor's seed path could not yield to the view, and `draft$`
 * was cleared nowhere). Only the named draft retires: a *refused* create has
 * no view to reach here, so it keeps its fields and the writer's words stay
 * (`b063aed2`'s rule, pinned in `store.test.js`).
 */
export const draft_answered = (id) => {
	const draft = get(draft$)
	if (draft && draft.id === id) draft$.set(undefined)
}

export const store = {
	local_settings$: (() => {
		const _default = {
			// **The preview pane, on the device's own word only.** It used to be
			// the wide screen's (`wants_preview || !is_phone$` in
			// `pages/Edit.svelte`): forced open on a desktop, shut on a phone,
			// neither of them asked. It is a device setting now, like the raw
			// door below, and `showing_preview` reads this and nothing else —
			// the width decides nothing (owner's ruling, 2026-09-25). A device
			// that never touched it shows no pane, and the eye in the editor
			// (offered on every screen, it used to be a phone's alone) is what
			// asks for one.
			explicit_preview: false,
			editing_id: undefined,
			showing_details: false,
			zoom: 1,
			clock_force_apes: false,
			alarms: [],
			// The clock's suncalc needs a location. There's no UI to change it
			// anymore — the setting was removed — so this default (Miami) is
			// what every install uses. Kept here, not on the token, because
			// "where is this device" is a device-local question.
			location: [25.70627, -80.1999],
			// **The raw textarea, for power users.** The editor is the field one
			// by default (`pages/Edit.svelte`, `docs/notes.md`): a title, parent
			// chips and a body, saved as a patch. The textarea is the whole note
			// with its block, and writing it is writing a value — the mount's
			// own kind of edit, offered here because it is a device setting.
			// Chosen in chunk's drawer, off the hot path, and offered on every
			// screen — the width decides nothing, so a phone that asks for the
			// textarea gets it (`Edit.svelte`'s `raw` is this setting alone;
			// owner's ruling, 2026-09-25).
			raw_editor: false,
			// **The two card zones' retirement** (`scaffold.js::scaffold_ink`).
			// Each use of a card's left half (the pencil: open the note in the
			// editor) or right half (the children glyph: walk in) dims that icon
			// a little more, until it is gone. A tally, and a device's own: it
			// is kept here with the other settings and never sent — no view
			// reads it and no other device inherits it.
			scaffold_edit: 0,
			scaffold_children: 0,
		}
		function get_settings() {
			try {
				const settings = localStorage.getItem("settings")
				return { ..._default, ...((settings && JSON.parse(settings)) || {}) }
			} catch {
				return _default
			}
		}
		function save(v) {
			// A webview may withhold storage — losing a setting is fine,
			// throwing mid-save is not.
			try {
				if (typeof v == "object")
					localStorage.setItem("settings", JSON.stringify(v))
			} catch { }
		}
		const { set, update, ...o } = writable(get_settings())

		return {
			set: (v) => {
				set(v)
				save(v)
			},
			update: (f) => {
				update(f)
				save(get(o))
			},
			...o,
		}
	})(),
	/** **The width, and nothing else.** This is a viewport question — is the
	 *  window narrow enough that the app draws its one-column shape — and the
	 *  name is the older word for it. **A finger is the other store**
	 *  (`is_touch$`): a narrow desktop window is not a phone, and a tablet in
	 *  landscape is, and a view that asks one of these must say which
	 *  (`Clock.svelte` wants this one — its breakpoint is the same query). */
	is_phone$: (() => {
		const _is_phone = () => !window.matchMedia("(min-width:768px)").matches
		const { subscribe, set } = writable(_is_phone())
		addEventListener("resize", () => set(_is_phone()))
		return { subscribe }
	})(),
	/** **A finger, never a width** — the house's touch question, in tavla's own
	 *  words (`apps/tavla/lib/env.js::touch`): no hover and a coarse primary
	 *  pointer, which is a phone or a tablet in the hand and *not* a narrow
	 *  desktop window. It is what a view asks when the question is whether a
	 *  finger can reveal something a mouse would hover, or whether putting the
	 *  caret in a field pops a keyboard (`Well.svelte`'s zone ink,
	 *  `Edit.svelte`'s focus). `change` is the honest signal: plugging a mouse
	 *  into a tablet flips this and never fires `resize`. */
	is_touch$: (() => {
		const q = window.matchMedia("(hover: none) and (pointer: coarse)")
		const { subscribe, set } = writable(q.matches)
		q.addEventListener("change", (e) => set(e.matches))
		return { subscribe }
	})(),
}
export const { local_settings$, is_phone$, is_touch$ } = store
