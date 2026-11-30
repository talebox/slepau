/**
 * **A whole room in one process** (`docs/vidni.md` §7.1, §7.2) — a fake box, the
 * two **real** halves of the screen store, and nothing else. No socket, no port,
 * no page: the room's entire conversation is three calls (`./wire.js`), so the
 * box behind them can be a plain object a cell keeps in its hand.
 *
 * **What the fake box models**, because it is what the room's law is made of
 * (`slepau/chunk/src/db/cue.rs::Cues::apply`, `slepau/chunk/src/socket.rs`):
 *
 *   - **a write is a patch at the groups it names.** `bed` and `show` merge field
 *     by field (a field named `null` clears it, a field left alone keeps what it
 *     had) and each group the act names is stamped with **the box's own clock**,
 *     remembering the act's author. `name` and `idle` are whole values. A patch
 *     that would leave a group nobody could draw is refused, and the row stays.
 *     A device's clock **names the body it was read from** (`bed.body`,
 *     `show.body`, `db/cue.rs::Body`): a sample about a body the row does not
 *     hold has its clock fields left aside, so an arrival-order race cannot fold
 *     the old track's second onto the new item.
 *   - **the answer to a write is the row that stands** — read *after* the merge,
 *     served with the box's `age_ms` (`Stage::json_at`) — and a redelivered act
 *     (same clock, author and words) is not stamped again.
 *   - **a write's notice carries the row it is about** (`stage/{device}`,
 *     `slepau/chunk/src/socket.rs`), and **the writer's own socket skips it**
 *     (`common/src/socket.rs`): the reply already set the writer's reading, so a
 *     press costs no re-read and every other socket fills its store from the push.
 *   - **a bare ping** (`{resource}`, no value) says a held resource moved, and it
 *     is delivered **to its own writer too** (`common/src/socket.rs`: *a bare ping
 *     is never skipped*). The reader then asks again, and the answer is the new
 *     row. The roster (`stage`) is no bare ping any more: its notice **carries
 *     the list** the read would answer, and it is delivered **to its author as
 *     well** (`SocketCtx::broadcast` — a reply carries one row, a picker draws
 *     the list). It is sent when a write moved **the row a picker draws** — a
 *     screen **appearing** with its first word, a `playing`, a `name`, a
 *     `show`, the row's **clock** (a beat's sample, a hand's seek) — and never
 *     for a write that only re-stamped a group (`Cues::apply`'s `before !=
 *     listed(now)` over the row without the box's stamps, the box's own rule;
 *     `room_roster.test.js`).
 *   - **a read** answers `{resource, value}` with the row, or `null`.
 *   - **arrival is the order**: a frame is applied when `flush()` (or `step()`)
 *     delivers it, so a cell can put a sample *after* a skip's answer on purpose
 *     — a race a socket runs on its own, made the cell's to walk.
 *
 * **What it deliberately does not model**: the network (a frame waits in an
 * inbox, not on a wire), the box's expiry of rows nobody touched, a pose row
 * (`pose/{device}` — a pose is applied by a reload, not by a room), the family,
 * a device directory (the roster here is the rows the box holds), and a
 * catalogue: a list is a reference, so its items come from the cell's own stub
 * of the owner's door (the `fetch` below).
 *
 * **It also does not model two pages.** `@stores/pose::device$` and
 * `@stores/sound` are one process's, and a real hand and a real screen are two;
 * a cell therefore says which half's turn it is (`as_hand` / `as_screen`), and
 * the two halves still share one element and one `attached$` — so a room's
 * script starts the screen's body before the hand attaches, exactly as two
 * devices would. **One element is one body**: `attach` pauses *the palm's* sound
 * (`hand.js::attach`), and in a room that is the screen's own element — the bed
 * is silent until the next row the device obeys, which is why a cell's press,
 * not its attach, is what puts a sound back in the room.
 */
import { get } from "svelte/store"
import { act_of, same_body, STAGE_FRESH_MS } from "../../apps/talebox/cue.js"
import { bar$ } from "./bar.js"
import * as hand from "./hand.js"
import { device$, pose$ } from "./pose.js"
import { attached$, route_music } from "./queue.js"
import * as screen from "./screen.js"
import { adopt, route_sound, stop as sound_stop } from "./sound.js"
import { back_with } from "./wire.js"

/** The screen this room is — the device that owns the row and the element. */
export const SCREEN = "nunup_batum"
/** The hand's own device id — the author of its acts, never the screen. */
export const HAND = "babab_dabab"

/** One media element, as much of it as the store touches: a body, its clock, and
 *  the events that say what it is doing. `play()`/`pause()` fire the events the
 *  store listens for — the element is the one writer of `playing` — and `end()`
 *  is a cell playing a body out. */
class FakeElement {
	constructor(tag) {
		this.tagName = String(tag)
		this.listeners = new Map()
		this.paused = true
		this.currentTime = 0
		this.duration = 0
		this.readyState = 0
		this.volume = 1
		this.muted = false
		this.error = null
		this.preload = ""
		this.poster = ""
		this.className = ""
		this.attributes = new Map()
		this.style = {}
		this.parentNode = null
		this._src = ""
	}
	get src() {
		return this._src
	}
	/** A new body: the clock starts over, exactly as the element's does. The store
	 *  only trusts `duration` after `loadedmetadata`, so a cell sets a length and
	 *  fires that event when it wants the strip to have one. */
	set src(next) {
		this._src = String(next ?? "")
		this.currentTime = 0
		this.duration = 0
		this.readyState = 0
		this.error = null
	}
	get classList() {
		return { add: () => {}, remove: () => {} }
	}
	addEventListener(type, fn) {
		if (!this.listeners.has(type)) this.listeners.set(type, new Set())
		this.listeners.get(type).add(fn)
	}
	removeEventListener(type, fn) {
		this.listeners.get(type)?.delete(fn)
	}
	setAttribute(name, value) {
		this.attributes.set(String(name), String(value))
	}
	removeAttribute(name) {
		this.attributes.delete(String(name))
	}
	appendChild(node) {
		node.parentNode = this
		return node
	}
	play() {
		this.paused = false
		this.fire("play")
		return Promise.resolve()
	}
	pause() {
		if (this.paused) return
		this.paused = true
		this.fire("pause")
	}
	load() {
		this.readyState = 0
	}
	/** **Play it out** — the end of the body, in the element's own words. */
	end() {
		this.currentTime = this.duration
		this.paused = true
		this.fire("ended")
	}
	fire(type, event = {}) {
		for (const fn of [...(this.listeners.get(type) ?? [])]) fn(event)
	}
}

/** The tiny page the two halves expect: elements are born out of it, the hidden
 *  roosts are appended to it, and `document.hidden` is the visibility the store
 *  reads (never a latch). Installed on `globalThis`, taken away by `close()`. */
function fake_page() {
	const listeners = new Map()
	const document = {
		hidden: false,
		createElement: (tag) => new FakeElement(tag),
		addEventListener: (type, fn) => {
			if (!listeners.has(type)) listeners.set(type, new Set())
			listeners.get(type).add(fn)
		},
		removeEventListener: (type, fn) => listeners.get(type)?.delete(fn),
		body: { appendChild: () => {} },
		documentElement: { appendChild: () => {} },
	}
	globalThis.document = document
	/** **The page's own events** — a cell says the tab came back
	 *  (`visibilitychange`), which is the store's own "say where the screen
	 *  really is" road (`./screen.js::watch`'s `refresh`). */
	document.dispatch = (type) => {
		for (const fn of [...(listeners.get(type) ?? [])]) fn({ type })
	}
	return document
}

/** A `svelte/store` over the box's answers, with the socket store's own start
 *  hook: the first listener asks, and an answer is what `set` is for. */
function store_of(value, start) {
	let held = value
	const listeners = new Set()
	let stop = null
	return {
		subscribe(fn) {
			listeners.add(fn)
			fn(held)
			stop ??= start?.() ?? null
			return () => {
				listeners.delete(fn)
				if (!listeners.size) {
					stop?.()
					stop = null
				}
			}
		},
		/** The value this reading holds — the start hook's own question
		 *  (`socket.ts::subscribeTo`'s `request_on: "undefined"` asks only when
		 *  the page holds nothing). */
		get: () => held,
		set(next) {
			held = next
			for (const fn of [...listeners]) fn(held)
		},
		update(fn) {
			this.set(fn(held))
		},
	}
}

/**
 * **The box** — see the module's doc for what it does and does not model. Every
 * method a cell needs is on the returned object; the wire door's three words
 * (`subscribeTo`, `send`, `maybe_request_update`) are what `./wire.js` calls.
 */
export function fake_box() {
	/** Every row the box holds, by device (`Cues::stages`), with the per-group
	 *  stamps it keeps (`Writ`) and the tail of accepted acts (`SAID_KEEP`). */
	const held = new Map()
	/** Every reading the box is serving, one store per subscriber (`SocketDB`'s
	 *  subscription, per page). */
	const subs = new Map()
	/** Frames waiting for `flush`/`step`, in arrival order. */
	const inbox = []
	/** Everything the box delivered, in order — the room's own conversation. */
	const delivered = []
	/** Every act the box accepted, in order — who wrote what, and when. */
	const accepted = []
	/**
	 * **Every read the page asked for**, by resource, in order — the budget a
	 * cell spends (`room_ask.test.js`'s owner burst): a subscription's first ask
	 * and every `maybe_request_update` land here; a write's reply does not
	 * (`replies` below). It is the fake box's stand-in for the wire's frames, so a
	 * cell can say what a press cost without counting timers.
	 */
	const reads = []
	/** Every write the box answered with a row — one per press that landed. */
	let replies = 0
	/** **The box's clock** — its own, never a writer's (§7.2), stepped once per
	 *  accepted act so two acts are two stamps, in the order they landed. */
	let clock = Date.now()

	const row_of = (device) => {
		if (!held.has(device))
			held.set(device, {
				stage: {
					at: 0,
					by: "",
					idle: "gear",
					bed: {
						at: 0,
						kind: "",
						source: "",
						record: "",
						index: 0,
						position: 0,
						duration: 0,
						playing: false,
						sampled_at: 0,
					},
					show: null,
				},
				writes: {},
				said: [],
			})
		return held.get(device)
	}

	/** The row as the wire serves it: the row, plus **the box's own age** — a
	 *  reader's clock is never subtracted from a writer's (`Stage::json_at`). */
	const row_json = (device) => {
		const row = held.get(device)
		if (!row) return null
		return { ...structuredClone(row.stage), age_ms: Math.max(0, clock - row.stage.at) }
	}

	/** The roster: every row the box holds, its `device` spliced in — the shape
	 *  `Chunk::Stages` answers (`socket.rs`). */
	const roster = () =>
		[...held.entries()]
			.filter(([, row]) => row.stage.at > 0)
			.map(([device, row]) => ({ ...structuredClone(row.stage), device, age_ms: Math.max(0, clock - row.stage.at) }))

	/** **The row as a picker draws it** (`db/cue.rs::drawn`, `Cues::listed`'s
	 *  fold): the row with the box's own stamps left out — the row's `at` and
	 *  `by` and each group's `at` say *when* and *who*, and every accepted act
	 *  rewrites them, so a comparison that carried one would re-list the roster
	 *  for a write no picker could see. Everything else a picker draws — the
	 *  `name`, the `idle`, the bed's words and clock, the `show`, the `error` — is
	 *  in it. */
	const drawn = (stage) => {
		const row = structuredClone(stage)
		delete row.at
		delete row.by
		if (row.bed) delete row.bed.at
		if (row.show) delete row.show.at
		return row
	}

	/** **The picker's answer, as the box compares it** (`Cues::listed`): every
	 *  fresh row, by the device and the row a picker draws (`drawn`). A write
	 *  re-lists the roster when this list changes, which is why a screen
	 *  appearing, a seek and a beat's clock re-list it. */
	const listed_now = () =>
		[...held.entries()]
			.filter(([, row]) => clock - row.stage.at <= STAGE_FRESH_MS)
			.map(([device, row]) => [device, drawn(row.stage)])

	/** **The one "same"** (`cue.js::same_body`) — a clock sample is about the body
	 *  it names, and the row's own body is read the same way on both ends, in the
	 *  client's one spelling (`wire_body`; `db/cue.rs::Body`). */
	const same = same_body

	/** Fold one act in, group by group — `Cues::apply`, in one page. */
	const apply = (device, act) => {
		const held_row = row_of(device)
		const existed = held_row.stage.at > 0
		const id = `${act.at}|${act.by}|${JSON.stringify(act)}`
		if (held_row.said.includes(id)) return { applied: false, listed: false, row: held_row }
		// **the picker's answer before the act** — the roster re-lists when the act
		// changed it (`Cues::apply`'s `before != self.listed(now)`), which is how a
		// screen appearing reaches every picker at once
		const before = listed_now()
		// **the box works on a copy** (`Cues::apply`): a refusal leaves the row
		// exactly as it stood — no group lands and no act is remembered, so a
		// refused act cannot half-write a name before the bed it names is refused
		const row = structuredClone(held_row)
		const stood = structuredClone(row.stage)
		// **the stamp is this act's, taken once, and committed only on accept** — a
		// refused act does not move the box's clock (the drift this cell pins: the
		// old fake stepped it before the refusals below, so every later age was a
		// tick older for an act that never landed)
		const at = clock + 1
		const wrote = (group) => (row.writes[group] = { at, by: act.by })
		if (act.name !== undefined) {
			if (act.name) row.stage.name = String(act.name)
			else delete row.stage.name
			wrote("name")
		}
		if (act.idle !== undefined) {
			row.stage.idle = act.idle
			wrote("idle")
		}
		if (act.bed !== undefined) {
			const named = act.bed ?? {}
			const next = { ...row.stage.bed }
			// **a clock sample names the body it was read from** (`db/cue.rs::Body`):
			// a sample of the track a `skip` just left is no word about the item that
			// stands, so its clock fields are left aside and the row keeps its own
			// second. A stale sample is not the writer's fault, so this is not a
			// refusal: the row that stands is the answer.
			const stale = named.body !== undefined && !same(named.body, next)
			const patch = { ...named }
			delete patch.body
			if (stale) for (const field of ["position", "duration", "playing", "sampled_at"]) delete patch[field]
			if (Object.keys(patch).length) {
				for (const field of ["kind", "source", "record"]) if (field in patch) next[field] = patch[field] ?? ""
				for (const field of ["index", "position", "duration", "playing", "sampled_at"]) if (field in patch) next[field] = patch[field] ?? 0
				// **a second with no sample anchor is an intent, and it does not tick**:
				// a hand's seek names where the room should go, not when it was read
				if ("position" in patch && !("sampled_at" in patch)) next.sampled_at = 0
				next.at = at
				if (!Number.isFinite(next.position) || next.position < 0) return { refused: "a bed's position is seconds" }
				if (!Number.isFinite(next.duration) || next.duration < 0) return { refused: "a bed's duration is seconds" }
				if (next.source && next.record) return { refused: "a bed is a list or a lone record, not both" }
				if (next.source && !next.kind) return { refused: "a bed on a list says its kind" }
				row.stage.bed = next
				wrote("bed")
			}
		}
		if (act.show !== undefined) {
			if (act.show === null) {
				row.stage.show = null
				wrote("show")
			} else {
				const named = act.show ?? {}
				// a film's clock names its film too (`Body`): a sample of the film a
				// hand replaced or dismissed is not the new picture's second, and it is
				// no refusal either — there is nothing to land
				const stale = named.body !== undefined && !same(named.body, row.stage.show)
				const patch = { ...named }
				delete patch.body
				if (stale) for (const field of ["position", "duration", "playing", "sampled_at"]) delete patch[field]
				if (Object.keys(patch).length) {
					const next = { ...(row.stage.show ?? {}) }
					for (const field of ["record", "kind", "list", "index", "position", "duration", "playing", "sampled_at", "until"])
						if (field in patch) next[field] = patch[field] ?? undefined
					next.at = at
					// a film's second with no anchor is an intent (`BedPatch::onto`'s rule)
					if ("position" in patch && !("sampled_at" in patch)) next.sampled_at = undefined
					if (!next.record && !next.list) return { refused: "a show names a record or a list" }
					// **a hold that ends before it began is no show** (`Show::validate`):
					// `until` is on the sample anchor's clock, or on the group's own stamp
					// when the patch is an intent with no anchor (a hand's `present`)
					if (next.until != null && Number(next.until) < Number(next.sampled_at ?? next.at))
						return { refused: "a show that ends before it began" }
					row.stage.show = next
					wrote("show")
				}
			}
		}
		// **the stage row carries no `pose`** (`docs/vidni.md` §7.1, §7.10): a
		// pose is `pose/{device}`'s one row, and the fake models no pose row at all
		if (act.error !== undefined) {
			if (act.error) row.stage.error = String(act.error)
			else delete row.stage.error
			wrote("error")
		}
		const applied = !existed || JSON.stringify(row.stage) !== JSON.stringify(stood)
		if (applied) {
			row.stage.at = at
			row.stage.by = String(act.by ?? "")
		}
		row.said.push(id)
		if (row.said.length > 8) row.said.shift()
		// **accepted is committed**: the copy replaces the row the box holds, and
		// the box's clock steps once for this act — a refused act returned above,
		// so it never moved the clock and a redelivery returned before it
		clock = at
		held.set(device, row)
		// **the roster is a list, not a clock** (§7.1): it re-lists exactly when the
		// row a picker draws moved (`before != listed_now()`), so a beat's clock and
		// a hand's seek both re-list it and a re-stamp does not
		const listed = JSON.stringify(before) !== JSON.stringify(listed_now())
		return { applied, listed }
	}

	/** **Deliver one frame**: a ping asks its readers again; a value sets every
	 *  subscription that is listening (a resource nobody holds is dropped, as the
	 *  socket drops a broadcast nobody listens for). **A value the writer's own
	 *  socket sent is skipped** (`common/src/socket.rs`): the page holds that row
	 *  from its reply, so the frame is recorded as the box's and sets nothing. The
	 *  roster's notice is not skipped — its writer is the hand whose own press must
	 *  move its picker (`SocketCtx::broadcast`). */
	const land = (frame) => {
		for (const sub of [...(subs.get(frame.resource) ?? [])]) if (sub.listening) sub.store.set(frame.value)
	}
	const deliver = (frame, { own = false } = {}) => {
		delivered.push(frame)
		if (!("value" in frame)) {
			if ([...(subs.get(frame.resource) ?? [])].some((sub) => sub.listening)) ask(frame.resource)
			return
		}
		if (!own) land(frame)
	}

	/** A read: queue `{resource}`, so its answer lands in arrival order. */
	const ask = (resource) => {
		reads.push(String(resource))
		inbox.push({ resource })
	}

	/** One queued frame, applied and answered (`Cues::apply` + `Chunk::Stage`). */
	const one = (frame) => {
		if (frame.act === undefined) {
			const resource = String(frame.resource)
			if (resource.startsWith("stage/")) return deliver({ resource, value: row_json(resource.slice("stage/".length)) })
			if (resource === "stage") return deliver({ resource, value: roster() })
			return deliver({ resource, value: null })
		}
		const device = String(frame.resource).startsWith("stage/") ? frame.resource.slice("stage/".length) : ""
		let outcome
		try {
			outcome = apply(device, JSON.parse(frame.act))
		} catch (why) {
			return frame.on_err?.(String(why?.message ?? why))
		}
		if (outcome.refused) return frame.on_err?.(outcome.refused)
		accepted.push({ device, act: JSON.parse(frame.act), applied: outcome.applied })
		// **A reply is a frame with a value, and the page applies it**
		// (`socket.ts::on_message`): the writer's reading holds the row its write was
		// answered with. This page is one socket and the room is two halves, so the
		// reply stands where the *other* half's socket would have heard the notice.
		const reply = row_json(device)
		land({ resource: frame.resource, value: reply })
		if (frame.on_ok) replies++
		frame.on_ok?.(reply)
		if (outcome.applied) {
			// **the notice carries the row it is about** (`socket.rs`), and the
			// writer's own socket skips it (`common/src/socket.rs`): a press is heard
			// once, as its reply, and never re-read. **The roster's notice carries the
			// list**, and unlike the row's it reaches its writer (`SocketCtx::broadcast`)
			// — a hand's own press is exactly when its picker must move, so no read is
			// queued for it either.
			deliver({ resource: frame.resource, value: reply }, { own: true })
			if (outcome.listed) deliver({ resource: "stage", value: roster() })
		}
	}

	const drain = () => {
		while (inbox.length) one(inbox.shift())
	}

	/** **The wire door's three words** (`./wire.js`). */
	const send = (message, on_ok, on_err) => {
		if (!("value" in message)) return ask(message.resource)
		inbox.push({ resource: message.resource, act: String(message.value), on_ok, on_err })
	}

	const maybe_request_update = (resource) => {
		if ([...(subs.get(resource) ?? [])].some((sub) => sub.listening)) ask(resource)
	}

	/** **A reading** — one store per subscriber, never one per resource: a hand is a
	 *  *page*, and its reading starts at `undefined` (`"not yet", never "no row"`)
	 *  even where another page is already reading the same row. Sharing the store
	 *  would hand a claim a row it never asked for — and hide the very state a
	 *  landing bar is in. A caller that already holds a row (a claim seeded from
	 *  the roster, `hand.js::held_row`) passes it as `init_with`, and
	 *  `request_on: "undefined"` (`socket.ts::subscribeTo`'s own rule) is what
	 *  keeps that from asking for the answer it has. */
	const subscribeTo = (resource, { init_with, request_on = "subscription" } = {}) => {
		const sub = { listening: false, store: null }
		sub.store = store_of(init_with, () => {
			sub.listening = true
			if (!subs.has(resource)) subs.set(resource, new Set())
			subs.get(resource).add(sub)
			// **the socket's own start hook** (`socket.ts::subscribeTo`): a mount
			// asks, unless the read is push-fed (`request_on: false`) or it already
			// holds an answer — a claim seeded from the roster's row asks for nothing
			// (`request_on: "undefined"`), and the row notices keep it current.
			if (
				request_on === "subscription" ||
				(request_on === "undefined" && sub.store.get() === undefined)
			)
				ask(resource)
			return () => {
				sub.listening = false
				subs.get(resource)?.delete(sub)
			}
		})
		return sub.store
	}

	return {
		/** Every frame delivered so far, in order — the room's conversation. */
		delivered,
		/** Every act the box folded in, in arrival order — `{device, act, applied}`. */
		accepted,
		/** The row the box holds, as the wire would serve it. */
		row: row_json,
		/** The roster as the box would list it. */
		roster,
		/** **The screen goes quiet** — its row is dropped and its readers told:
		 *  `Cues::apply`'s prune, and what a device that stopped beating leaves. The
		 *  row has no value to carry (`null` is what a read would answer); the roster
		 *  carries the list it now is, like every roster notice. */
		remove: (device) => {
			const gone = held.delete(String(device))
			if (!gone) return false
			deliver({ resource: `stage/${device}` })
			deliver({ resource: "stage", value: roster() })
			return true
		},
		/** **Deliver everything** — every act applied, every answer, ping and
		 *  re-read, in arrival order. */
		flush: drain,
		/** **Deliver exactly one frame** — the arrival order is the cell's to walk
		 *  when a race is the thing being pinned. */
		step: () => {
			if (!inbox.length) return false
			one(inbox.shift())
			return true
		},
		/** Frames still in flight. */
		pending: () => inbox.length,
		/** **Every read the page asked for**, in order — resource names. */
		reads,
		/** **How many reads one resource cost** — a press's budget. */
		reads_of: (resource) => reads.filter((one) => one === String(resource)).length,
		/** **Every write the box answered** with a row (one per landed press). */
		replies: () => replies,
		/** The wire door's three words. */
		subscribeTo,
		send,
		maybe_request_update,
		/** **Write an act as a given author** — how a cell puts the room into a
		 *  state before it starts (a list already playing), through the real merge. */
		write: (device, act) => send({ resource: `stage/${device}`, value: JSON.stringify(act) }),
	}
}

/**
 * **The room, up.** Installs the fake page, backs the wire with a fresh box, and
 * starts the device half watching its own row (`pose$` is `screen`, `device$` is
 * [`SCREEN`]). The hand half boots once, so the cast door and the roster exist;
 * every timer either half opened is closed by `close()`.
 *
 * `facts` is kurji's facts door for the records a cell plays
 * (`{id: {kind, mime, name, poster}}`) and `playlists` is rilti's `GET
 * /rilti/playlists` answer — the two owners a room with a list in it asks. The
 * stub is the **cell's**, never the store's: a list is a reference, and its
 * items stay with the service.
 */
export function room({ facts = {}, playlists = [] } = {}) {
	const page = fake_page()
	const box = fake_box()
	back_with(box)
	// the room starts detached, with a body-less palm
	attached$.set(null)
	// **the palm's own queue is not modelled** (`./hand.js` installs these at its
	// own load): this room's one element is the screen's, so a sound the *device*
	// starts must not be read as the hand's own cast — the route would answer the
	// device's draw with a hand's act on the row it just drew.
	route_sound(null)
	route_music(null)
	sound_stop()
	device$.set(SCREEN)
	pose$.set("screen")
	const release = hand.boot()
	const unwatch = screen.watch()

	/** The two owners' doors, as `fetchJson`/`fetchE` reach them (`fetch`). */
	const answer = (url) => {
		const said = String(url)
		if (said.startsWith("/rilti/playlists")) return { playlists }
		const facts_of = said.match(/^\/kurji\/kurji\/([^/?]+)\/facts/)
		if (facts_of) {
			const one = facts[decodeURIComponent(facts_of[1])]
			if (!one) return null
			return {
				name: one.name ?? facts_of[1],
				mime: one.mime ?? "audio/mpeg",
				kind: one.kind ?? "audio",
				poster: one.poster ?? "",
			}
		}
		return null
	}
	const previous = globalThis.fetch
	globalThis.fetch = (url) => {
		const body = answer(url)
		if (!body)
			return Promise.resolve({
				ok: false,
				status: 404,
				statusText: "Not Found",
				headers: { get: () => null, has: () => false },
				json: async () => null,
				text: async () => "not here",
			})
		return Promise.resolve({
			ok: true,
			status: 200,
			statusText: "OK",
			headers: { get: () => null, has: () => false },
			json: async () => body,
			text: async () => JSON.stringify(body),
		})
	}

	/** **Whose turn is it.** One process plays two pages, so the harness says whose
	 *  device id `me()` answers with while a half acts — and a half's own async
	 *  continuations run inside its own block. **`pose$` is that page's pose**
	 *  (`docs/vidni.md` §7.10): a hand page is `hand`, so the device half is inert
	 *  while the hand's element is being pressed — exactly as it is in a browser
	 *  where the two are two documents. */
	const as = async (id, fn) => {
		const was_device = get(device$)
		const was_pose = get(pose$)
		device$.set(id)
		pose$.set(id === SCREEN ? "screen" : "hand")
		try {
			return await fn()
		} finally {
			device$.set(was_device)
			pose$.set(was_pose)
		}
	}

	/** Let every promise the room already made settle — one macrotask, so a
	 *  promise chained off a promise is not left half-run. */
	const settle = async () => {
		for (let i = 0; i < 25; i++) await Promise.resolve()
		await new Promise((resolve) => setTimeout(resolve, 0))
		for (let i = 0; i < 25; i++) await Promise.resolve()
	}

	/** The sound element the room's bed plays through (`@stores/sound`'s one). */
	const element = () => adopt({ appendChild: () => {} })

	return {
		box,
		screen,
		hand,
		device: SCREEN,
		phone: HAND,
		/** **The screen's turn** — deliver what the box holds and let the device
		 *  draw it, with `device$` naming the screen. */
		as_screen: (fn) => as(SCREEN, fn),
		/** **The hand's turn** — press something the way a hand's page would. */
		as_hand: (fn) => as(HAND, fn),
		/** **A hand's press, not its answer**: a press's promise *is* the box's
		 *  reply (`hand.press` resolves on `send`'s `on_ok`), and the box only
		 *  answers when the room is drained — so a cell writes the press inside the
		 *  hand's turn and reads the result after the next `flush`. */
		hand_press: (fn) => as(HAND, () => void fn()),
		/** Deliver everything the room has said, and let it settle. */
		flush: async () => {
			await as(SCREEN, () => box.flush())
			await settle()
			await as(SCREEN, () => box.flush())
			await settle()
		},
		settle,
		element,
		/** **The tab comes back** — `visibilitychange` on this page, which is the
		 *  device's own "say where the screen really is" road (`watch`'s
		 *  `refresh`): a clock sample written with no act behind it. */
		wake: () => page.dispatch("visibilitychange"),
		/** The bar, as every surface draws it (`@stores/bar::bar$`). */
		bar: () => get(bar$),
		/** The hand's reading of the screen it is on (`@stores/screens::claimed$`). */
		claimed: () => get(hand.claimed$),
		/** Which screen the hand is on (`@stores/queue::attached$`). */
		attached: () => get(attached$),
		/** **The room is already playing a list** — the act a hand's cast writes
		 *  (`cue.js::act_of`'s `load`), folded by the box like any other act. */
		play_list: (session) => box.write(SCREEN, act_of("load", { at: Date.now(), by: HAND, session })),
		/** Close the room: every timer the two halves opened, the page's stub and
		 *  the wire's box. A cell calls this from `t.after`, so a failing cell leaves
		 *  no beat and no claim ticking behind it. */
		close: async () => {
			await as(SCREEN, () => hand.detach())
			unwatch?.()
			release?.()
			sound_stop()
			back_with(null)
			globalThis.fetch = previous
			delete globalThis.document
		},
	}
}
