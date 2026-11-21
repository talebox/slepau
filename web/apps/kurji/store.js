import { SocketDB } from "../../common/stores/socket"
import { make_socket, in_app, on_resume, on_wire_back } from "../../common/stores/bridge"
import { fetchE, is_offline } from "@utils/network"
import { make_no_box } from "../../common/utils/backoff.js"
import { writable, get, derived } from "svelte/store"
import notifications from "../../common/stores/notifications"
import { batch_upload } from "../../common/utils/utils"
import { fetchJson } from "../../common/utils/network"
import media from "../../common/stores/media"
import { setStatus } from "../../common/stores/status"
import { title_of } from "./refs"
import { ping_effects } from "./resource_ping"
import { removed_line } from "./remove_line"
import { rows_for } from "./search_rows"
// The one bucket every lanli ask in this island shares (`lanli.js`): the
// overlay's search is one more asker of the same door, so it is paced like
// the rest rather than spending what a walk's `/kurji/about` needs.
import { lanli, paced } from "./lanli.js"
// The one thing kurji asks a note: its name. A title is a field on chunk's
// view, so this is chunk's socket and chunk's store — deliberately the same
// object chunk's island uses, not a second connection to the same stream
// (`web/apps/chunk/store.js`).
import { db as chunk_db } from "../chunk/store"
import { empty_membership, home_of, refusal_line } from "./views"
import {
	PULL_DEADLINE_MS,
	PULL_TIMEOUT_LINE,
	cached,
	load_places,
	load_snapshot,
	prime,
	pull_open,
	pull_state,
	refresh_facts,
	refresh_runs,
	same_corpus,
} from "./snapshot"

export const editing_id$ = writable()
/** The ids the room currently shows, in order — what the lightbox
 * walks with ←/→ so you never have to go back to the grid to move on.
 * One writer: `Room.svelte`. */
export const view_list$ = writable([])

/** The batch ids this page minted (`@stores/media`'s `drop_id`) — the
 * library's body-drop and the room's own view-drop both add theirs. The
 * ingest run card suppresses any run whose id is here (`ingest.js`'s
 * `is_own_drop`): those arrivals already have the upload card, and one
 * arrival gets one voice (`docs/ingest_status.md` §4). */
export const own_drops = new Set()

// ── the room's question (docs/room.md §1–§3) ───────────────────────────

/** A blank question — everything you own, both wings. The home view is
 * minted with exactly this (`docs/kurji.md`: `Membership::default`,
 * flat, newest), and `+` starts from it (`docs/room.md` §1). `layout` is
 * a shape *word* (`SHAPES`); `group` its label when the word is
 * `group-by`. The wire's `{shape, name}` object exists only at the
 * PATCH/create edge (`layout_wire`). */
export const blank_question = () => ({
	membership: empty_membership(),
	q: "",
	clock: "taken",
	order: "newest",
	layout: "flat",
	group: "",
})

/** The one question the room is asking — `{membership, q, clock, order,
 * layout}`, `engine.js`'s own shape. Module-scoped so switching to Albums
 * and back keeps the narrowing; the island's unmount resets it. */
export const question$ = writable(blank_question())
/** The saved view the question was loaded from — including the room's
 * own, which the bare route loads by id. **`null` means exactly one
 * thing now** (`docs/room.md` §1): the `+` scratch at `BASE/new`,
 * nothing loaded and nothing minted. Deciding what an edit *means*
 * (PATCH or nothing) hangs off this. */
export const view_id$ = writable(null)
/** Whether the rail (the builder drawer) is open — browse vs build. */
export const rail_open$ = writable(false)

/**
 * The snapshot — the box's own facts, marks and places, `snapshot.js`'s
 * shape. `null` until the first pull; every update is a new object so
 * `engine.js`'s per-snap caches key off identity. Components sweep this;
 * only this store pulls it.
 */
export const snap$ = writable(cached())

/**
 * The pull's own state — `pull_state`'s four words plus the sentence a
 * failed one carries. Every `!snap` screen reads this, so a spinner can
 * never be the last word: while a pull is out it is "loading", and when
 * one ends with nothing to show it is "failed", says why, and offers the
 * retry. (K2 of `docs/ui/plan.md` §Owed.) One writer: `pull_snapshot`.
 *
 * `offline` is the failure being the core's own "there is no box" 503
 * (`@utils/network`'s `is_offline`): the library isn't refusing, there is
 * nobody to ask — so the screen says one sentence and stops instead of
 * offering a retry that can only fail (`Offline.svelte`).
 */
export const pull$ = writable({ state: "idle", err: "", offline: false })

/** When the pull in flight went out (ms), `null` when none is out. */
let pull_since = null
/** The current pull's own failure sentence, kept while it stands. */
let pull_err = ""
/** …and whether that failure was the core saying there is no box. */
let pull_offline = false
/** Which pull is the current one: an answer from a pull the room already
 * gave up on must not land over a newer one. */
let pull_n = 0
let pull_timer
/** Somebody asked for the snapshot — `ensure_snapshot`'s edge, and the one
 * thing that lets a ping heal a failed or hung pull: an island that never
 * opened the room never pays for one. */
let pull_wanted = false
/**
 * **A ping that asked while a pull was already out.** The pull on the wire may
 * have read its facts pages before the record it is being told about landed,
 * and `pull_open` refuses a second pull — so *this ask* has nowhere to go.
 * Dropping it was the bug: a box with a library in it takes a while to walk
 * its places, and a record that lands in that window stayed invisible until
 * an unrelated ping or a reload (measured: the pixels lane's `kurji-arrival`
 * holds the places walk open, uploads, and the open room stays 12 cells). The
 * ask is therefore *owed*, never forgotten: it runs once the pull on the wire
 * lands (`pull_snapshot`'s `finally`). One ping, one ask, deferred — not a
 * poll, and never two pulls at once.
 */
let snap_owed = false

/**
 * **The no-box clock** (`backoff.js`): a read that was told there is no box
 * waits longer before the next one — 2 s → 5 → 15 → 30, and the cap holds —
 * instead of asking at the online cadence for ever. Only *automatic* asks
 * ride it; a person's own retry never waits. Anything answering again puts
 * it straight back on the fast cadence (`note_answer`).
 */
const no_box = make_no_box()
let no_box_timer

/** A door answered "there is no box": step the wait, and arm the poll's own
 * next round — a ping-driven poll would otherwise stop dead the moment the
 * wire stopped pinging (`docs/offline.md`). */
export const note_no_box = () => {
	// **One step per round.** A pull, a view read and a run ask can all be
	// told "no box" within the same breath — that is one answer from an
	// absent box, not three, and the ladder must not skip its 2 s step.
	if (!no_box.allowed()) return
	const wait = no_box.refused()
	clearTimeout(no_box_timer)
	no_box_timer = setTimeout(() => {
		no_box_timer = undefined
		if (pull_wanted) pull_snapshot()
	}, wait)
}

/** **The island is gone** (`Index.svelte`'s destroy): no poll is owed by a
 * page nobody is on, and the clock starts from the fast cadence next time. */
export const stop_asks = () => {
	no_box.answered()
	clearTimeout(no_box_timer)
	no_box_timer = undefined
}

/** Something answered — a landed pull, a view read, a resumed page, the
 * wire back, a socket opening: the online cadence, at once. A narrow read
 * that lands while the library is still owed asks for it now — waiting for
 * a ping would leave the room on its one sentence with nothing scheduled. */
export const note_answer = () => {
	stop_asks()
	if (pull_wanted && !get(snap$)) pull_snapshot()
}

/** May an automatic page read leave now? The no-box clock's answer — a
 * person's own read never asks (`Room.svelte`'s `load_view`: a re-mount or a
 * listing re-arrival is not somebody opening the view). */
export const auto_read = () => no_box.allowed()

/** Say what the pull is doing, through the one pure rule (`snapshot.js`). */
const publish_pull = () =>
	pull$.set({
		state: pull_state({ snap: get(snap$), started: pull_since, err: pull_err }),
		err: pull_err,
		offline: pull_offline,
	})

/**
 * Pull the whole snapshot (facts → marks → places), progressively: facts
 * pages land on `snap$` as they fold when nothing is on screen yet, so
 * first paint doesn't wait for the last page.
 *
 * **A fresh pull is a fresh corpus** (`docs/room.md` §2): the landed snap
 * is adopted as it came — no old word-sets ride over it, because they
 * were answered against a library this pull may have changed; the
 * settling loop re-asks the question's own words. The pages of a pull
 * never prime the cache, so an ask in flight is never handed a
 * half-pulled snapshot, and **the token is re-checked after every
 * await** — a pull the room stopped waiting for must not land, neither
 * its facts nor its places, over the one that replaced it.
 *
 * A failed pull leaves `snap$` alone, says so on `pull$` and **does not
 * latch**; neither does one that never settles — past `PULL_DEADLINE_MS`
 * the room stops waiting on it (the sentence is `PULL_TIMEOUT_LINE`) and
 * the next ask may pull. A partial library is not a failure: it lands
 * with `sources.facts: partial` and its own sentence, and `pull_state`
 * says `ready`.
 */
export async function pull_snapshot({ by = "auto" } = {}) {
	const started = Date.now()
	// An automatic ask that has just been told there is no box waits the
	// clock's time (`backoff.js`); a person's own retry never does — they are
	// standing in front of it, and the answer is theirs to read.
	if (by === "auto" && !no_box.allowed()) return
	if (!pull_open(pull_since, started)) return
	pull_wanted = true
	const n = ++pull_n
	pull_since = started
	pull_err = ""
	pull_offline = false
	publish_pull()
	clearTimeout(pull_timer)
	pull_timer = setTimeout(() => {
		if (n !== pull_n) return
		pull_since = null
		pull_err = PULL_TIMEOUT_LINE
		publish_pull()
		// A pull that never settles must not swallow an owed ask either
		// (`docs/room.md` §2: past the deadline the next ask may pull). The
		// held pull's own answer, if it ever lands, is discarded by `pull_n`.
		if (snap_owed) {
			snap_owed = false
			pull_snapshot()
		}
	}, PULL_DEADLINE_MS)
	try {
		const old = get(snap$)
		const fresh = await load_snapshot((partial) => {
			if (n !== pull_n || old) return
			snap$.set(partial)
			publish_pull()
		})
		if (n !== pull_n) return
		snap$.set(prime(fresh))
		const placed = await load_places(fresh)
		if (n !== pull_n) return
		// The places walk is a long await: a `/kurji/members` answer may
		// have landed on this very corpus while it ran, and `placed` shares
		// the same `facts`/`marks` maps — so its landed sets ride along
		// (`docs/room.md` §2), and so do the in-flight stamps those sets
		// answer to (`snap.asks`): a `null` without its stamp is a wait
		// nothing could ever bound. A cache that has moved to another corpus
		// is not this snapshot's to keep.
		const live = cached()
		snap$.set(
			prime(
				live && live.sets?.size && same_corpus(live, fresh)
					? { ...placed, sets: live.sets, asks: live.asks }
					: placed,
			),
		)
		note_answer()
	} catch (err) {
		// **A poll that found no box is not an error the person must see**
		// (`docs/offline.md`, "The honesty state is the machine's"): the
		// standing state is already on the machine's hue, and a log line per
		// round was the "strange offline" the owner read in logcat. A real
		// refusal still says why, and still earns the retry.
		const absent = is_offline(err)
		if (absent) note_no_box()
		else console.error("snapshot", err)
		if (n !== pull_n) return
		// A partial library is not a failure: what landed beats the error,
		// and `pull_state` says so — only nothing-to-show earns a sentence.
		if (!get(snap$)) {
			pull_offline = absent
			pull_err = refusal_line("Couldn't load the library", err)
		}
	} finally {
		if (n === pull_n) {
			clearTimeout(pull_timer)
			pull_since = null
			publish_pull()
			// **The record that landed while this pull was out is still owed
			// its read.** Its ping was refused by `pull_open` above and nothing
			// else will ask: this pull's facts pages may already have been read
			// before the record was there, and a room that waits for the next
			// unrelated ping is a room that missed the arrival. One deferred
			// ask — never a loop: this new pull owes only if another ping lands
			// while *it* is out.
			if (snap_owed) {
				snap_owed = false
				pull_snapshot()
			}
		}
	}
}

/** The mounting room's move: ask once, never twice.
 *
 * **…and a room that mounts with a snapshot in hand still asks the box.** The
 * cache is one page session's (`snapshot.js`'s `cached`), and the room is an
 * island in a shell that swaps islands without reloading the page: coming back
 * to kurji mounts the room over the snapshot the *last* visit left, which is
 * whatever the box said then. Everything filed since — a picture `gen_image`
 * drew while its asker was in the chat (`docs/tavla.md`), a drop from another
 * device — arrived as a `media` ping an unmounted island cannot hear (a
 * snapshot is nobody's subscription, and a hidden tab's socket hears nothing),
 * so nothing re-reads for it: the wall draws the old library until an
 * unrelated ping or a reload. The owner's report, 2026-11-21: *generated
 * images with Lyra … they never showed up in Kurji*, with the room's tab
 * holding a snapshot eleven pings older.
 *
 * So the ask is made once per mount, through the same coalesced door the pings
 * use (`snap_ask`: one pull at a time, a ping that lands while it is out is
 * owed, a failed or hung pull can never latch it shut). The snapshot in hand
 * stays on screen while it lands — a pull is pages, and `prime` puts each one
 * up — so a mount costs the room a refresh, never a spinner, and never a second
 * pull.
 */
export const ensure_snapshot = () => {
	pull_wanted = true
	if (!get(snap$)) pull_snapshot()
	else snap_ask()
}

/** How long a burst of `media` pings folds into one view request. Must stay
 * above the grid's swap animation (300ms) so two never run at once. */
const VIEWS_COALESCE_MS = 400

/** How long a burst of pings folds into one snapshot-shaped ask — the
 * whole re-pull, the naming leg's facts refresh and the runs ask all share
 * it. Wider than the views' window: a pull is whole pages, not one ask,
 * and an ingest pings once per landed batch — the room repaints from the
 * ask, so a couple of seconds behind the box is honest and cheap. */
const SNAP_COALESCE_MS = 2000

/**
 * Coalesce a burst of pings into one ask — the rule
 * `maybe_request_views`/`maybe_refresh_snapshot` already paid: lead with
 * the first (a single ping lands at once), then let the rest of the burst
 * fold into one more, and no more than one ask per `ms` while the pings
 * keep coming. `fn` is the request itself; the returned function is what a
 * ping calls, as often as it likes.
 */
const coalesce = (ms, fn) => {
	let cooling
	let pending = false
	const go = () => {
		if (cooling) {
			pending = true
			return
		}
		fn()
		cooling = setTimeout(() => {
			cooling = undefined
			if (!pending) return
			pending = false
			go()
		}, ms)
	}
	return go
}

/** The room's whole re-pull — `media` (a record changed) or `tree` (the
 * canonical tree moved) is what earns it, places walk included. Gated on
 * `pull_wanted` exactly as the pull has always been: an island that never
 * opened the room pays for nothing, and one whose pull failed or hung is
 * healed by the next ping instead of latched silent for the session. */
const snap_ask = coalesce(SNAP_COALESCE_MS, () => {
	if (!pull_wanted) return
	// A pull already out owns the door (`pull_open`); this ask is owed to the
	// moment it lands, because its record may be newer than that pull's pages.
	if (!pull_open(pull_since, Date.now())) {
		snap_owed = true
		return
	}
	pull_snapshot()
})

/** The naming leg's refresh (`snapshot.js`'s `refresh_facts`): `ingest/tree`
 * pages the facts alone — a record lands nameless and joins the facts when
 * its tree leg names it (`docs/anchor.md` §ingest) — so a newly named
 * record still shows up without the room paying for a places walk or a
 * marks read. */
const facts_ask = coalesce(SNAP_COALESCE_MS, () => {
	if (pull_wanted && no_box.allowed())
		refresh_facts().then((snap) => snap && snap$.set(snap))
})

/** The run view's own one-ask door (`snapshot.js`'s `refresh_runs`): an
 * ingest ping is **never** a snapshot trigger any more — the card's
 * numbers come from `GET /kurji/ingest/runs`, folded onto the live
 * snapshot, and one number never has two sources
 * (`docs/ingest_status.md` §6). */
const runs_ask = coalesce(SNAP_COALESCE_MS, () => {
	if (pull_wanted && no_box.allowed())
		refresh_runs().then((snap) => snap && snap$.set(snap))
})

class MediaDB extends SocketDB {
	constructor() {
		// This store isn't only media's: chunk's editor pulls it in through
		// the media picker (`apps/chunk/comps/MediaPicker.svelte`), so inside the
		// Talebox shell it must go through
		// the bridge like every other socket. A real `WebSocket` there dials
		// Tauri's own origin and dies; the bridge answers a stream the core
		// doesn't carry with an honest refusal instead. `carried` names which
		// of the two this is — the core never closes a socket it carries, so a
		// resume has no `on_open` to re-ask its reads (`on_resume` below).
		super("/kurji/stream", make_socket, { carried: in_app })
		// `media/<id>` is only ever the box working on its own: the derive
		// task finishing a webp (`db/task/mod.rs`) and the probe reading a
		// file's metadata (`db/probe.rs`). Both still refresh whatever is on
		// screen — they just aren't news, and a thousand-photo ingest would
		// otherwise turn the corner gear once per photo. A person's change
		// pings `tree` or `ingest/*`, which stay news.
		this.quiet_resources = ["media/"]
	}
	/** The wire opened — the first dial or any redial: somebody can answer
	 * again, so the no-box clock is over (`backoff.js`). */
	on_open() {
		super.on_open()
		note_answer()
	}
	/**
	 * Request update for view subscribers with at least 1 listener.
	 *
	 * Coalesced, because every mutation the server sees broadcasts its own
	 * `media` ping and a batch sends one per item: twenty deletes answered one
	 * at a time is twenty whole-list swaps, each interrupting the last one's
	 * animation. Lead with the first (a single change should land instantly),
	 * then let the rest of the burst collapse into one more. The window is
	 * wider than the grid's transition so two can never overlap.
	 */
	maybe_request_views() {
		if (this.views_cooling) {
			this.views_pending = true
			return
		}
		Object.entries(this.subs).forEach(([k, v]) => {
			if (k.startsWith("views") && v.request_on && v.listening) {
				this.send(this.request_for(v))
			}
		})
		this.views_cooling = setTimeout(() => {
			this.views_cooling = undefined
			if (!this.views_pending) return
			this.views_pending = false
			this.maybe_request_views()
		}, VIEWS_COALESCE_MS)
	}
	/** Same cooling, wider window, for the room's snapshot: only a snap
	 * somebody asked for gets re-pulled — an island that never opened the
	 * room never pays for one, and one whose pull failed or hung is healed
	 * by the next ping instead of latched silent for the session. */
	maybe_refresh_snapshot() {
		snap_ask()
	}
	/** The naming leg's own ask (`snapshot.js`'s `refresh_facts`): the facts
	 * pages alone, folded onto the live snapshot — no marks, no places walk
	 * — so a record the tree just named still shows up in the room. Same
	 * cooling and gate as the whole pull. */
	maybe_refresh_facts() {
		facts_ask()
	}
	/** The run view's own ask (`snapshot.js`'s `refresh_runs`): one request
	 * to `GET /kurji/ingest/runs`, folded onto the live snapshot so the
	 * card's numbers move. Same cooling and gate as the whole pull. */
	maybe_refresh_runs() {
		runs_ask()
	}
	on_message(text) {
		let m = super.on_message(text)

		// Resource changes. An **ingest ping is never a snapshot trigger**
		// (`resource_ping.js`, `docs/ingest_status.md` §6): the whole re-pull
		// takes the facts pages, the marks and the places walk, and a run card
		// is not worth that every two seconds. `ingest/blobs` asks the run
		// view's own door; `ingest/tree` adds the facts pages, because the
		// naming leg is what makes a record newly visible — and the runs, so
		// the card's own numbers still move.
		if (m.resource && typeof m.value === "undefined") {
			const eff = ping_effects(m.resource)
			if (eff.views) this.maybe_request_views()
			if (eff.snapshot) this.maybe_refresh_snapshot()
			if (eff.facts) this.maybe_refresh_facts()
			if (eff.runs) this.maybe_refresh_runs()
			if (eff.record) this.maybe_request_update(eff.record)
		}

		return m
	}
}

export const db = new MediaDB()

/**
 * The page came back after the shell froze it, and the shell's socket never
 * saw its wire die: ask every open read again (`SocketDB.refresh`, through
 * `wake`). The browser's own edge — `visibilitychange` and `focus` — is the
 * same call, inside the store; where no shell hosts us this subscribes to
 * nothing (`on_resume`, stores/bridge.ts).
 *
 * **And a page or a wire coming back is a box answering again**: the no-box
 * clock goes straight back to the fast cadence, and a room that was waiting
 * out a backed-off pull asks now rather than at the end of the wait.
 */
const back = () => {
	const was_offline = no_box.refusals() > 0
	note_answer()
	db.wake()
	if (was_offline && pull_wanted) pull_snapshot()
}
on_resume(back)
// The shell's wire leaving `offline` is the reconnect a carried socket can
// never see (`@stores/bridge`'s `on_wire_back`); the same move.
on_wire_back(back)

/**
 * The asker's views, as the socket's own list door answers them (`views`,
 * kurji seam 2): the tabs' list, and the one place the web names the home
 * view — `views.js`'s `home_of`, the row marked `root`.
 *
 * Lazy, like every `subscribeTo`: the ask goes out when the first surface
 * subscribes. A listing arrives with no `root` row only on a box this
 * build doesn't know (`Tabs.svelte` re-asks).
 */
export const views$ = db.subscribeTo("views", { request_on: "subscription" })

/** The home view's id — the room's floor, `library` at birth. Every
 * listing door with no view of its own asks this one. */
export const home_id$ = derived(views$, (list) => home_of(list)?.id)

function mediaDelete(id) {
	return fetchE(`/kurji/kurji/${id}`, { method: "DELETE" }).then((v) => v.json())
}



const query_to_uri = (query) =>
	typeof query === "object"
		? (Object.entries(query).length ? "?" : "") +
		Object.entries(query)
			.filter(([k, v]) => k && v)
			.map(([k, v]) => encodeURIComponent(k) + "=" + encodeURIComponent(v))
			.join("&")
		: query

export const query_from_uri = (query) =>
	typeof query === "string"
		? Object.fromEntries(
			query
				.replace(/^\?/, "")
				.split("&")
				.map((v) => {
					v = v.split("=")
					return [decodeURIComponent(v[0]), decodeURIComponent(v[1])]
				})
				.filter(([k, v]) => k && v)
		)
		: query

export const make_query = (query) => {
	query = query_from_uri(query ?? "")
	// console.log(query)
	// query = { ...base_query, ...query }
	return query_to_uri(query)
}

let notification_id

export const actions = {
	media: {
		...media,
		post_many: (...v) =>
			media.post_many(...v).then((v) => {
				db.maybe_refresh_snapshot()
				return v
			}),
		patch: ({ id, ...v }) => {
			setStatus(fetchJson(`/kurji/kurji/${id}`, { method: "PATCH", body: v }), { on_resolve: "Changes saved!" }).then((v) =>
				v.json()
			)
		},
		/** The quiet promotion. "Curated" retired as a UI word with the
		 * tier (docs/kurji.md) — this puts a record on the counter
		 * (`Media::counted`), a custody fact, not a cost caste — so an act
		 * of curation (an album made, a link shared) puts what it touches
		 * on the counter and never says a word about it. Warmth is *not*
		 * this call's: a promotion schedules nothing (`slepau/kurji/src/
		 * db/def.rs`'s own test), and the derives follow demand — a drop's
		 * record is queued by the drop door itself, a rendered page by
		 * `socket::prewarm_page` (`docs/kurji.md`, seam 1). `tier:
		 * "curated"` is the wire's own retained spelling of that fact for
		 * `PATCH /kurji/kurji/{id}` (`MediaPatch`); nothing outside this
		 * door ever sees the word.
		 * `quiet`: not even the chrome's save tick; the act that called
		 * this already reported itself. */
		warm_many: async (ids) => {
			for (const id of ids)
				await fetchJson(`/kurji/kurji/${id}`, {
					method: "PATCH",
					body: { tier: "curated" },
					quiet: true,
				}).catch(() => {})
			db.maybe_refresh_snapshot()
		},
		/** What still points at one record (`GET /kurji/kurji/{id}/refs`):
		 * `[{service, id}, …]` — the lightbox's "Used by" line. */
		refs_of: (id) => fetchE(`/kurji/kurji/${id}/refs`).then((v) => v.json()),
		/** The batched ask (`POST /kurji/refs`) — the delete dialog's
		 * conscience: `{id: [{service, id}], …}`, claimed ids only. The door
		 * takes 512 ids per ask, so bigger batches go in slices. Quiet: a
		 * read that has to be a POST, like chunk's search. */
		refs_many: async (ids) => {
			const out = {}
			for (let i = 0; i < ids.length; i += 512)
				Object.assign(
					out,
					await fetchJson("/kurji/refs", {
						body: { ids: ids.slice(i, i + 512) },
						quiet: true,
					}).then((v) => v.json())
				)
			return out
		},
		/** Where a record's bytes sit in your machines' trees
		 * (`GET /kurji/kurji/{id}/spots`): `{spots: [{host, dirs, name, entry}]}`. */
		spots_of: (id) => fetchE(`/kurji/kurji/${id}/spots`).then((v) => v.json()),
		/** A note's name, for "Used by" and the delete ask — `null` when the
		 * note isn't yours to see (or the door isn't reachable from here).
		 *
		 * The title is a *field* on the note's view (`props.title`), and the
		 * view is the chunk service's, so the ask goes over **chunk's socket**
		 * — the store's own `db`, imported rather than dialed again: one page,
		 * one `SocketDB` per stream. A second socket on `/chunk/stream` would
		 * be a second id space on one channel (`app/src/bridge.js`, CARRIED),
		 * and two sockets numbering their requests from 1 answer each other's.
		 * The HTTP door hands out the note's *record* — text, with no fields
		 * on it — which is exactly what this must not parse (`docs/notes.md`). */
		note_title: (id) =>
			chunk_db
				.send_promise({ resource: `chunks/${id}` })
				.then(([view]) => title_of(view), () => null),
		remove_many: (v_array) =>
			batch_upload(
				v_array,
				mediaDelete,
				({ done, failed = 0 }) => {
					notification_id = notifications.add({
						id: notification_id,
						// The batch's own whole, never a sum recomputed from
						// the callback's counters (`remove_line.js`): a
						// second drop joining the running pump runs that sum
						// past the plan this queue opened with.
						value: removed_line(done, v_array.length, failed),
						timeout: 0,
					})
				},
				(results, failed = []) => {
					notifications.add({
						id: notification_id,
						timeout: 10000,
						value: failed.length
							? `Removed ${results.length} item(s), ${failed.length} failed.`
							: `Removed ${results.length} items successfully!`,
					})
					notification_id = undefined
					db.maybe_refresh_snapshot()
				}
			),
	},
}

/** One screenful for both legs — the overlay's group shows twenty
 * (`@utils/search`'s `PER_GROUP`), and a view's page caps a page at 100. */
const SEARCH_LIMIT = 20

/** `GET /kurji/search?q=&limit=` — the librarian's own words for a record
 * (`slepau/lanli/src/search.rs`): the weighted walk over told, caption,
 * tags, seen text, labels and name, scoped to the asker. Through the
 * island's one bucket (`lanli.js`): kurji's read doors carry no per-IP
 * governor of their own (`docs/kurji.md`), so the bucket is
 * this side's own politeness — while it is closed the ask never leaves
 * the client, and a 429 the model doors still name holds the next ask for
 * the wait the door named. `rows_for` reads any refusal as an
 * absent librarian and falls back to the name ask. */
const lanli_search = paced(lanli, (query) =>
	fetchE("/kurji/search", { query: { q: query, limit: SEARCH_LIMIT }, quiet: true }).then((v) =>
		v.json()
	)
)

/** The view a page ask rides: **the one the room has loaded**, or — with
 * nothing loaded (the `+` scratch, another island wearing this store) —
 * the home view, the room's floor. A loaded view needs no ask; the floor
 * is named by the `views` list, asked once for the ask that has no id. */
const asked_view = async () => {
	const loaded = get(view_id$)
	if (loaded) return loaded
	const [list] = await db.send_promise({ resource: "views" })
	return home_of(Array.isArray(list) ? list : [])?.id
}

/** One page of a view's own listing: `{search, ids, limit}` out, the
 * page's media rows back. `ids` is the librarian's answer joining the
 * name hits — the server unions a *named, owned* id into the view's sieve
 * (`slepau/kurji/src/socket.rs`, `cut_of`), attic included and even when
 * the view's membership leaves it out. There is no second resource: the
 * ask rides the view's own page (`views/{id}/paged`), the same door the
 * picker reads. */
const paged_search = (query, ids) =>
	asked_view()
		.then((view) =>
			view
				? db.send_promise({
						resource: `views/${view}/paged`,
						value: JSON.stringify({ search: query, ids, limit: SEARCH_LIMIT }),
					})
				: [[], null]
		)
		.then(([answer]) => (Array.isArray(answer?.data) ? answer.data : []))

/**
 * Kurji's source for the chrome's overlay (`@utils/search`, loaded through
 * `island.js`): `[{id, title}]` — the librarian's hits and the name hits in
 * one page.
 *
 * **Two legs, and the page is the second one.** `GET /kurji/search` names
 * the records the question reached — a caption, a tag, a word someone told
 * the box, not just a filename — and the ids that land ride into the view's
 * own page as `CursorQuery.ids`, which unions a *named, owned* record into
 * its sieve even when the view's membership leaves it out
 * (`slepau/kurji/src/socket.rs`, `cut_of`). The page is what answers — it
 * holds the record and its name, while lanli only names it — and
 * `search_rows.js` joins the two and chooses each row's title from the
 * field that accounted for the query.
 *
 * **The librarian is optional; the names are not.** A door not carried, a
 * refusal, a 400 on a query it cannot cut: the lanli leg is `[]` and the
 * view goes out with no ids, exactly the ask that was made before there was
 * a librarian. A partial answer beats none — the overlay would otherwise
 * blank the filename hits behind a service that is allowed to be missing.
 *
 * Media has no HTTP door for names — the search lives in the view's own
 * paged door (`views/{id}/paged`), the one every listing reads. So this
 * asks once, by id: the view the room has loaded, else the home view — a
 * view's own answer either way, no second listing and no tail the server
 * happens to ignore. The ask is a one-off request, and the view's page is
 * only ever subscribed by the pickers (`apps/chunk/comps/MediaPicker.svelte`,
 * `apps/tavla/MediaPicker.svelte`), which take a page only when its `search`
 * is the question their own field is asking (`common/comps/picker.js::accepts`).
 *
 * A one-off ask dials the socket if nothing on the page holds it — from
 * chunk, say. Nothing watches it afterwards, so it is let go the way a view's
 * last watcher lets it go: after the grace, not for the page's life.
 */
export const search = (text) => rows_for(text, { lanli: lanli_search, media: paged_search })
