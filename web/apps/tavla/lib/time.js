/**
 * A stamp, as a person reads it.
 *
 * Two visible forms, one rule each: a **row** carries the date (`stamp` — a
 * date is data, `docs/ui/plan.md` §The chat's own silence), and a message's
 * own line also carries the relative phrase (`MsgSlot.svelte` hands it in
 * from `@utils/utils::passed_since_pretty`, this lib does not read a clock
 * for it). Behind both stands `when`: the local time in words, and the same
 * instant in the machine-readable form a `<time datetime>` wants. All of them
 * take Unix seconds, which is what a node's `at` is (`docs/tavla.md` §9, P4).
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
const pad = (n) => String(n).padStart(2, "0")

/** Sunday first, the way `getDay` counts. */
const WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]

/**
 * The date a row carries (`docs/ui/plan.md` §The chat's own silence): a date
 * is data, not chrome, so a list never says "5 s ago" — today is its clock
 * time (`09:59`), yesterday is Wednesday's own word, the last week is the day
 * it was (`Mon`), and older is the day and month (`12/08`). The absolute
 * instant stays in the `<time>`'s `title` and `datetime` (`absolute`, `iso`).
 *
 * `now` is handed in so the rule is testable without a clock (`time.test.js`).
 */
export function stamp(secs, now = new Date()) {
	const at = new Date((secs || 0) * 1000)
	const days = Math.round((midnight(now) - midnight(at)) / DAY)
	// A stamp in the future is clock skew, not a promise: read it as today.
	if (days <= 0) return `${pad(at.getHours())}:${pad(at.getMinutes())}`
	if (days === 1) return "Yesterday"
	if (days < 7) return WEEKDAYS[at.getDay()]
	return `${pad(at.getDate())}/${pad(at.getMonth() + 1)}`
}
