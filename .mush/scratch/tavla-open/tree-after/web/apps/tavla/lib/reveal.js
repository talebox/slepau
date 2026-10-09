/**
 * The letter reveal — decoration over the box's throttled states.
 *
 * While a turn streams, the box pings ~4/s and every refetch is a whole
 * new state (docs/tavla_sync.md): the answer used to land in visible
 * 250 ms steps. Between two states the new tail is revealed a few
 * characters a frame instead, paced to finish just before the next
 * state is expected — the cadence is measured from the states as they
 * come (a smoothed interval), not assumed from the box's constant.
 *
 * Decoration by construction: what shows is always a prefix of the last
 * state received, never a character the box hasn't sent; a `snap` (the
 * turn ended, the saved view replaced the live message) shows the whole
 * value at once; the first state a message is seen in shows whole too —
 * it's the state, not a transition. Losing the animation costs nothing.
 *
 * Pure: time comes in as an argument (ms on any monotonic clock — the
 * component passes `performance.now()`), the frames are the caller's
 * (AssistantMessage.svelte). Tested bare in reveal.test.js.
 */

/**
 * @param {object} [opts]
 * @param {number} [opts.seed]   cadence assumed until one is measured, ms
 * @param {number} [opts.lead]   the sweep ends at this fraction of the cadence
 * @param {number} [opts.smooth] weight of the newest interval in the estimate
 * @param {number} [opts.floor]  the estimate never goes below this, ms
 * @param {number} [opts.ceil]   …nor above: a silence (a tool running) is not
 *                               a cadence, and a reveal must never crawl
 */
export function create_reveal({ seed = 250, lead = 0.9, smooth = 0.3, floor = 50, ceil = 1000 } = {}) {
	/** The last state received. */
	let target = ""
	/** The sweep: from `from` characters at `began` to all of them at `ends`. */
	let from = 0
	let began = 0
	let ends = 0
	/** When the target last grew, and the smoothed interval between growths. */
	let last_tick = null
	let cadence = seed
	let measured = false
	/** The last string handed out, so an unchanged frame is the same string. */
	let last = ""

	const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v))

	/** How many characters show at `now`. */
	function length_at(now) {
		if (now >= ends) return target.length
		const p = (now - began) / (ends - began)
		let len = from + Math.floor((target.length - from) * clamp(p, 0, 1))
		// Never end on a lone high surrogate: the pair shows whole, next frame.
		const c = target.charCodeAt(len - 1)
		if (len < target.length && c >= 0xd800 && c <= 0xdbff) len -= 1
		return Math.max(from, len)
	}

	/** The whole of `text` shows at once — nothing in flight. */
	function snap(text) {
		target = text ?? target
		from = target.length
		began = ends = 0
	}

	/**
	 * A state arrived at `now`. Grows the sweep toward it when it extends
	 * the last one; snaps otherwise (a first state, a replaced one).
	 * Returns true when a sweep is running and frames are wanted.
	 */
	function feed(text, now) {
		text = text ?? ""
		if (last_tick === null) {
			last_tick = now
			snap(text)
			return false
		}
		if (text === target) return !settled(now)
		if (!text.startsWith(target)) {
			snap(text)
			return false
		}
		const interval = clamp(now - last_tick, 0, ceil)
		if (interval > 0) {
			cadence = measured ? cadence + smooth * (interval - cadence) : interval
			cadence = clamp(cadence, floor, ceil)
			measured = true
		}
		last_tick = now
		from = length_at(now)
		target = text
		began = now
		ends = now + cadence * lead
		return true
	}

	/** The prefix to show at `now`. */
	function shown(now) {
		const len = length_at(now)
		if (last.length !== len || !target.startsWith(last)) last = target.slice(0, len)
		return last
	}

	/** Nothing left to reveal at `now`. */
	function settled(now) {
		return length_at(now) >= target.length
	}

	return { feed, snap, shown, settled, cadence: () => cadence }
}
