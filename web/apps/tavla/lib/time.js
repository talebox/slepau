/**
 * A stamp, as a person reads it.
 *
 * **The clock time is one rule** (`time_of`): a numeral in the device's own
 * hour cycle — `09:59` where the system is a 24-hour one, `9:59 AM` where it
 * is not — never overridden by this file. Both a message's own line and a
 * row's stamp read it.
 *
 * **The day is said once, between the days** (the owner's ruling,
 * 2026-09-28): a day's first message carries a label above it (`day_label`:
 * `Today`, `Yesterday`, else the system's own short date), and the messages
 * under it carry their clock time alone — a wall of `Yesterday` says nothing
 * about any one message. `day_labels` says where those labels stand. The same
 * rule names the sticky label a scrolling log wears at its top — and a drawn
 * list is a **window** whose top is cut mid-history, so where a label stands is
 * read against the message above the window (`above`): a day is owed only where
 * it really turns there.
 *
 * Two further visible forms, one rule each: a **row** carries the date
 * (`stamp` — a date is data, `docs/ui/plan.md` §The chat's own silence), and a
 * message's own line also carries the relative phrase on its hover
 * (`MsgSlot.svelte` hands it in from `@utils/utils::passed_since_pretty`, this
 * lib does not read a clock for it). Behind both stands `when`: the local time
 * in words, and the same instant in the machine-readable form a `<time
 * datetime>` wants. All of them take Unix seconds, which is what a node's `at`
 * is (`docs/tavla.md` §9, P4).
 */

/** The local, absolute time: `2026-09-16, 14:32:07` in whatever the browser's
 *  locale spells. */
export const absolute = (secs) => new Date(secs * 1000).toLocaleString()

/** …and the same instant for a `<time datetime>`: ISO 8601, UTC. */
export const iso = (secs) => new Date(secs * 1000).toISOString()

/**
 * The `<time>` triple as one rule: the reading on screen, the instant a machine
 * reads, and what a hover adds.
 *
 * A row's `title` is the bare absolute instant; a message's own line also
 * carries the relative phrase (`13 s ago — <absolute>`) — `ago` is that phrase,
 * handed in by the message band's own reader of the clock
 * (`MsgSlot.svelte`, `@utils/utils::passed_since_pretty`), so the composition
 * has one home and no surface invents its own hover.
 */
export function when(secs, { ago = null } = {}) {
	// **Total, by rule** — a surface may hold a slot with no instant yet: a
	// ghost whose view has not landed (`MsgSlot.svelte`), a hit without an
	// `at` (`Sidebar.svelte`), a row that has never had a message (`row.at`
	// is 0, not 1970). `iso`/`absolute` take a real instant, and given none
	// they mint an Invalid Date whose `toISOString()` throws *inside a
	// render* — which is how a just-sent message vanished from its own
	// sender's chat while the box saved it and every other device drew it.
	// No instant, no triple; the surface's own guard draws nothing.
	if (!(secs > 0)) return null
	return {
		text: stamp(secs),
		datetime: iso(secs),
		title: ago ? `${ago} ago — ${absolute(secs)}` : absolute(secs),
	}
}

/** Whole days between two local midnights — the calendar's days, not 24-hour
 *  blocks, so an evening and the next morning are "yesterday" and not "22 h". */
const DAY = 86400000
const midnight = (d) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()

/** The local midnight a moment belongs to — **the key a day is cut by**: the
 *  label rows' own cut (`day_labels`), and a burst's (`lib/runs.js::time_marks`:
 *  one clock never describes two days). */
export const day_of = (secs) => midnight(new Date((secs || 0) * 1000))
const pad = (n) => String(n).padStart(2, "0")

/** Sunday first, the way `getDay` counts. */
const WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]

/**
 * The date a row carries (`docs/ui/plan.md` §The chat's own silence): a date
 * is data, not chrome, so a list never says "5 s ago" — today is its clock
 * time (`time_of`: the device's own hour cycle), yesterday is Wednesday's own
 * word, the last week is the day it was (`Mon`), and older is the day and
 * month (`12/08`). The absolute instant stays in the `<time>`'s `title` and
 * `datetime` (`absolute`, `iso`).
 *
 * `now` is handed in so the rule is testable without a clock (`time.test.js`).
 */
export function stamp(secs, now = new Date()) {
	const at = new Date((secs || 0) * 1000)
	const days = Math.round((midnight(now) - midnight(at)) / DAY)
	// A stamp in the future is clock skew, not a promise: read it as today.
	if (days <= 0) return time_of(secs)
	if (days === 1) return "Yesterday"
	if (days < 7) return WEEKDAYS[at.getDay()]
	return `${pad(at.getDate())}/${pad(at.getMonth() + 1)}`
}

/**
 * **The clock time, in the device's own hour cycle** (the owner's ruling,
 * 2026-09-28: *"keep showing everything as 24hr/12hr depending on user's system
 * settings"*): `09:59` where the system is 24-hour, `9:59 AM` where it is not.
 * Nothing here overrides the cycle — no `hour12`, no hand-rolled `pad` — so a
 * person's own settings are what they read, and the rule is one home for a
 * message's line, a row's stamp and anything else that shows a time.
 *
 * `locale` is the device's unless a test hands one in (`time.test.js` pins both
 * cycles by naming `en-GB` and `en-US`).
 */
export function time_of(secs, locale = undefined, hour12 = undefined) {
	const d = new Date((secs || 0) * 1000)
	// **The cycle is the device's; the shape is the house's.** A 24-hour system
	// reads `09:59` — zero-padded, as this island has always written a time —
	// and a 12-hour one reads the locale's own convention (`9:59 AM`), because
	// `hour: "2-digit"` on a 12-hour device pads to `09:59 AM`, which is not how
	// anybody writes it.
	//
	// The cycle is *asked of the locale by formatting*: `resolvedOptions()`
	// leaves `hour12`/`hourCycle` null unless a caller named one (ICU 78 and the
	// browsers alike), so the only honest probe is whether the locale writes a
	// day period at all. `hour12` is that answer, unless a caller names one —
	// the tests name both, because a machine is one locale and the rule has two
	// branches (`time.test.js`).
	const cycle = hour12 ?? writes_day_period(locale)
	const shape = cycle
		? { hour: "numeric", minute: "2-digit", hourCycle: "h12" }
		: { hour: "2-digit", minute: "2-digit", hourCycle: "h23" }
	return new Intl.DateTimeFormat(locale, shape).format(d)
}

/** Does this locale write a day period (`AM`/`PM`)? One o'clock in the
 *  afternoon is the probe: a 12-hour reading names it, a 24-hour one does not. */
function writes_day_period(locale) {
	return new Intl.DateTimeFormat(locale, { hour: "numeric" })
		.formatToParts(new Date(2026, 0, 1, 13))
		.some((part) => part.type === "dayPeriod")
}

/**
 * **The day a run of messages stands in**, as the label above its first one
 * (`docs/ui/plan.md` §The chat's own silence, the owner's ruling 2026-09-28):
 * `Today`, `Yesterday`, else the **system's own short date** (`8/27/2026`,
 * `27/08/2026` — whatever the device writes). A future instant is clock skew,
 * not a promise: it reads as today, exactly as `stamp` reads it.
 *
 * The whole point is that this is said **once per day**, between the days — the
 * messages under it keep their clock time alone, and the sticky label a
 * scrolling log wears at its top (`Log.svelte`, five seconds after the scroll
 * stops) is this same rule read for the message at the top edge.
 */
export function day_label(secs, now = new Date(), locale = undefined) {
	const at = new Date((secs || 0) * 1000)
	const days = Math.round((midnight(now) - midnight(at)) / DAY)
	if (days <= 0) return "Today"
	if (days === 1) return "Yesterday"
	return at.toLocaleDateString(locale)
}

/**
 * **Where the day labels stand** in a conversation read oldest-first: one
 * before each day's first message, and never two for one day. `instants` is
 * the log's own order (a node's `at`); each answer carries the index of the
 * message it stands before and the words `day_label` gives.
 *
 * A log of one day has exactly one label — the day it happened — and an empty
 * log has none; the view draws a label row at each index it is handed
 * (`Log.svelte`, the change this rule was prepared for).
 */
/** **A day nobody can see**: the seed a window's first row is read against when
 *  something stands above it that this device cannot read — the box named a key
 *  no run here holds, or a message with no `at`. `day_of` answers a number, a
 *  local midnight, so no real day ever equals it: the row states nothing rather
 *  than a day nobody can see. */
const UNREAD = Symbol("unread day")

/**
 * **Where the day labels stand** in a conversation read oldest-first: one
 * before each day's first message, and never two for one day. `instants` is
 * the log's own order (a node's `at`); each answer carries the index of the
 * message it stands before and the words `day_label` gives.
 *
 * A log of one day has exactly one label — the day it happened — and an empty
 * log has none; the view draws a label row at each index it is handed
 * (`Log.svelte`, the change this rule was prepared for).
 *
 * **`above` is the message standing over the list** (`lib/messages.js::predecessor`,
 * handed down as `store/views.js::edges`: `{key, message}`, the message null
 * where the box named a key this device does not hold). The drawn list is a
 * **window** (`docs/tavla.md` §3) whose top is cut mid-history, so its first row
 * no longer starts the read: the rule is **seeded with what stands above it**
 * instead of with nothing, one reading for the three cases. `null` — nothing
 * stands above (the log's own first message, or a read with no window) — is
 * today's reading exactly: the first row is the read's own first and states the
 * day it is in. A predecessor this device holds: the first row states a day
 * **only where its own differs** (`day_of`), because the day said over the row
 * above is not said twice over this one, while every turn inside the window is
 * still labelled. A predecessor whose `message` or `at` is not known: **nothing
 * at all** is stated — a day must not be claimed for a boundary nobody can see.
 * (What name such a row wears is `lib/runs.js::is_run_head`'s own ruling, and
 * not this one.)
 */
export function day_labels(instants = [], now = new Date(), locale = undefined, above = null) {
	const out = []
	// The loop's `held` is **what stands above**, not nothing: the predecessor's
	// own day, `UNREAD` where it cannot be read, or `null` where nothing stands
	// there — which no day equals, so the first row states its own as it always
	// has, and the turns after it are labelled either way.
	let held = above == null ? null : above.message?.at > 0 ? day_of(above.message.at) : UNREAD
	;(Array.isArray(instants) ? instants : []).forEach((secs, i) => {
		const day = day_of(secs)
		if (day === held) return
		// A boundary nobody can see says nothing — and the day it stands before is
		// held all the same, so the window's own turns are labelled as usual.
		const unseen = held === UNREAD
		held = day
		if (unseen) return
		out.push({ i, secs, text: day_label(secs, now, locale) })
	})
	return out
}
