import { fetchE } from "./network"

// applyDiff lives in its own dependency-free module so it's testable in Node
export { applyDiff, fnv1a } from "./diff.js"
// The shared regexes, likewise (the note renderer's test wants them)
export * from "./regex.js"

export const stringToColour = (str) => {
  let hash = 0;
  str.split('').forEach(char => {
    hash = char.charCodeAt(0) + ((hash << 5) - hash)
  })
  let colour = '#'
  for (let i = 0; i < 3; i++) {
    const value = (hash >> (i * 8)) & 0xff
    colour += value.toString(16).padStart(2, '0')
  }
  return colour
}

export const SECONDS = {
	s: 1,
	m: 60,
	h: 60 * 60,
	d: 60 * 60 * 24,
	w: 60 * 60 * 24 * 7,
	M: 60 * 60 * 24 * 30.4,
	Y: (new Date(2070, 0) - new Date(1970, 0)) / 1000 / 100 /** As of AD 2000 */,
}
export const fraction_digits_chunk = (unit, value) => ["M", "Y"].includes(unit) && value < 10 ? 1 : 0;
export const fraction_digits_samn = (unit, value) => ["M", "Y", "d", "h", "m"].includes(unit) ? 1 : 0;

// 31556925.445
/**
 * Turns seconds since epoch to pretty time elapsed since then
 * Something like `1s`, `1m`, etc...
 * @param {*} v
 * @returns [pretty time, millis until a change]
 */
export function passed_since_pretty(v, fraction_digits = fraction_digits_chunk) {
	const secs = Number(v)
	if (!secs) return
	let seconds = Date.now() / 1000 - secs
	if (seconds < 1) {
		seconds = 0
	}
	for (const [unit, value] of Object.entries(SECONDS).reverse()) {
		if (seconds >= value || (seconds === 0 && unit === 's')) {
			const v = seconds / value
			const f_digits = fraction_digits(unit, v)
			const accuracy = Math.pow(0.1, f_digits)
			let secs_until = value * accuracy - (seconds % (value * accuracy))
			if (secs_until > SECONDS.d) {
				// To prevent overflow of the delay/interval
				secs_until = SECONDS.d
			}
			return [v.toFixed(f_digits) + " " + unit, secs_until * 1000]
		}
	}
}
export function second_to_pretty(seconds, precision = 0) {
	for (const [unit, value] of Object.entries(SECONDS).reverse()) {
		if (Math.abs(seconds) >= value) {
			const v = seconds / value
			const exponent =
				precision || (["M", "Y"].includes(unit) && v < 10 ? 1 : 0)
			return v.toFixed(exponent) + " " + unit
		}
	}
}
/**
 * Turns `<n><unit>` into seconds, where unit is one of `smhdwMY`.
 * Ex `1m` -> `60`, `3d` -> `259200`. A bare number is already seconds and
 * comes back as-is, so an admin can type either.
 * If `default` is supplied, this will be returned when the string can't be parsed
 */
export function parse_seconds(v, _default = undefined) {
	if (_default === undefined) _default = v
	if (typeof v !== "string") return v
	const s = v.trim()
	const match = /^(\d+(?:\.\d+)?)\s*([smhdwMY])$/.exec(s)
	if (match) {
		const n = Number(match[1])
		const m = SECONDS[match[2]]
		if (m && Number.isFinite(n)) return Math.round(n * m)
	}
	// No unit: it's already seconds.
	const n = Number(s)
	if (s !== "" && Number.isFinite(n)) return Math.round(n)
	return _default
}

const BYTES = { B: 1, KB: 2 ** 10, MB: 2 ** 20, GB: 2 ** 30 }

/**
 *
 */
export function bytes_to_pretty(bytes, precision = 0) {
	for (const [unit, value] of Object.entries(BYTES).reverse()) {
		if (Math.abs(bytes) >= value) {
			const v = bytes / value
			const exponent = precision || (unit != "B" && v < 10 ? 1 : 0)
			return v.toFixed(exponent) + " " + unit
		}
	}
}

/** What a person may type for a size, in any case. `parse_bytes`'s side of
 * `bytes_to_pretty`, plus the shorthands nobody should have to spell out. */
const BYTES_IN = {
	b: 1,
	k: 2 ** 10, kb: 2 ** 10, kib: 2 ** 10,
	m: 2 ** 20, mb: 2 ** 20, mib: 2 ** 20,
	g: 2 ** 30, gb: 2 ** 30, gib: 2 ** 30,
	t: 2 ** 40, tb: 2 ** 40, tib: 2 ** 40,
}

/**
 * Turns `<n><unit>` into bytes, where unit is one of `b k m g t` with or
 * without the `b` and in any case. Ex `12gb` -> `12884901888`, `1.5 GB` ->
 * `1610612736`. A bare number is already bytes and comes back as-is, so a
 * keeper can type either — the sibling of `parse_seconds`, same forgiveness.
 * If `_default` is supplied, it comes back when the string can't be read.
 */
export function parse_bytes(v, _default = undefined) {
	if (_default === undefined) _default = v
	if (typeof v !== "string") return v
	const s = v.trim()
	const match = /^(\d+(?:\.\d+)?)\s*([a-zA-Z]+)$/.exec(s)
	if (match) {
		const n = Number(match[1])
		const m = BYTES_IN[match[2].toLowerCase()]
		if (m && Number.isFinite(n)) return Math.round(n * m)
	}
	// No unit: it's already bytes.
	const n = Number(s)
	if (s !== "" && Number.isFinite(n)) return Math.round(n)
	return _default
}

const SI_PREFIX = {
	Y: 10 ** 24,
	Z: 10 ** 21,
	E: 10 ** 18,
	P: 10 ** 15,
	T: 10 ** 12,
	G: 10 ** 9,
	M: 10 ** 6,
	k: 10 ** 3,
	m: 10 ** -3,
	u: 10 ** -6,
	n: 10 ** -9,
	p: 10 ** -12,
	f: 10 ** -15,
	a: 10 ** -18,
	y: 10 ** -21,
	z: 10 ** -24,
}

/**
 * Turns si suffixed number into number. Ex `5k` -> `5000`
 * If `default` is supplied, this will be returned when the string can't be parsed
 */
export function parse_si_prefix(v, _default = undefined) {
	if (_default === undefined) _default = v
	if (typeof v !== "string") return v
	let match = /(\d+)(\w*)/.exec(v)
	if (match) {
		let digit = match[1]
		let multiplier = SI_PREFIX[match[2]] || 1
		digit = Number(digit)
		if (multiplier && !Number.isNaN(digit)) {
			return digit * multiplier
		}
	}
	return _default
}

// "1 copy" / "3 copies" — a user-facing line never says "copy(ies)".
// Promoted here by its third caller (auth/Desk, talebox/Home, vreji).
export const plural = (n, one, many = `${one}s`) =>
	`${n} ${n === 1 ? one : many}`

export function str_insert(source, index, string) {
	if (index > 0) {
		return source.substring(0, index) + string + source.substr(index)
	}

	return string + source
}
export function str_remove(source, from, to) {
	return source.substring(0, from) + source.substring(to)
}

/**
 * **A person's cached data is not the device's.** `tavla:cache` holds the
 * rooms and transcripts one signed-in person fetched and read; the next
 * person to use this browser must not open onto them (report 2026-09-28: a
 * sign-in on a shared browser showed the last person's chats — the owner's
 * ruling: *a user's data/fetch caches aren't automatically carried over to
 * the next signed in user*). Called on the way out, before the navigation,
 * while this page can still write storage.
 *
 * The next candidates, deliberately not touched in this pass:
 * `chunk/store.js`'s `user_data` and `settings` (a person's, once their
 * shape is known), and `samn/store.js`'s `period` — a device preference,
 * not a person's, and it stays.
 */
export function forget_device() {
	try {
		localStorage.removeItem("tavla:cache")
	} catch {}
}

export function logout() {
	forget_device()
	fetch(`/auth/logout`).then(() => location.href = "/")
}

/**
 * Where to send someone to sign in, and back.
 *
 * `?path=` is the *complete* redirect target: login uses it verbatim, so the
 * caller passes its own pathname, base and all (see
 * `common/utils/base.test.js`). It was hand-built in ten places, half of them
 * forgetting to encode it — which is a redirect that breaks on the first `?`
 * or `#` in the path it was supposed to return you to.
 */
export function login_href(path = location.pathname + location.search) {
	return `/login?path=${encodeURIComponent(path)}`
}

/** Go sign in, and come back here. */
export function login() {
	location.href = login_href()
}

/** How many files of one batch cross at once (`batch_upload`'s pool). A
 * browser holds about six connections per host over HTTP/1.1 and the box
 * seals — and may convert — each upload on its own, so a small pool is the
 * whole gain: the next file leaves while the last one's request is still
 * open. Three is the neighbourhood. A drop of sixty photos stops paying
 * sixty round trips one after another, and three of the six connections are
 * still free for the page's own traffic (the room's socket, the fence's
 * call) — sixty sockets at once would be a firehose, and no more of the
 * box's sealing happens in parallel for it. */
export const UPLOAD_POOL = 3

const UPLOADS = {}
/**
 * Upload a batch of files, a few at a time.
 *
 * The batch's whole is known when its queue opens: `total` is stamped on
 * **every** `status_callback` payload — the initial one, each per-file
 * progress report, the success and the failure — so a lane drawing
 * `{done, left, failed}` can put the count against the batch's own whole
 * instead of a sum recomputed from the counters (which a second drop
 * joining the same queue runs past that plan).
 *
 * `UPLOAD_POOL` files are on the wire at once and the rest wait their turn.
 * The pool is rolling: a file that lands or fails frees its worker to take
 * the next off the queue, so the pool stays full until the queue is empty.
 * The first call creates the store and drives it; a second drop arriving
 * mid-batch pushes onto the same pile and returns, and the running pool
 * picks its files up — one batch, the plan its queue opened with.
 *
 * `left` counts the waiting files **and** the crossing ones: an in-flight
 * file is neither landed nor gone, so nothing looks finished early. With N
 * on the wire `progress` is the pool's, not one file's: `loaded` is every
 * crossing file's own bytes so far, `total` the bytes those files
 * announced. A lane drawing `landed + progress.loaded` against the batch's
 * byte plan (`uploads.js`'s `upload_row`) then only grows as files land —
 * one file's `progress` would make it jump backwards whenever a big file in
 * flight was swapped for a small one.
 *
 * `done` is in **completion** order, not submission order: a result is
 * appended as it lands. Checked before the pool: no caller zips the answers
 * against its input (`media.ts`'s `post_many` hands them to `uploaded_ids`,
 * whose fence call takes a list; `chunk/pages/Edit.svelte` pairs them by
 * the name the box kept), and a failed file leaves no result at all.
 *
 * `on_file`, when given, is the optional **per-file report** —
 * `on_file(file, result)` as one lands, `on_file(file, null, error)` as one
 * fails — and `file` is the very element this queue dequeued, not an index or
 * a name. That is what lets a caller holding a row per file (tavla's tray)
 * pair a result with its own row by identity: `done` is in completion order
 * and a failure shifts every answer after it, so nothing else is honest. A
 * caller that passes none is exactly as it was.
 *
 * @param {*} files The file glob array
 * @param {*} upload_callback Callback (file) => Promise
 * @param {*} status_callback Gets {result, done, left, failed, total, progress}
 * @param {*} done_callback Gets (results, failed)
 * @param {*} key
 * @param {*} on_file Optional per-file report (file, result, error?)
 */
export async function batch_upload(
	files,
	upload_callback,
	status_callback,
	done_callback = () => { },
	key = "default",
	on_file
) {
	if (!Array.isArray(files)) return
	let store = UPLOADS[key]
	if (!store) {
		store = UPLOADS[key] = { queue: [], done: [], failed: [] }
		store.queue.push(...files)
	} else {
		// If you found a store, someone else is using it, just add to the pile and return
		store.queue.push(...files)
		return
	}

	// The batch's whole, known when its queue opens. Every event below carries
	// it, so a lane's denominator never shrinks while a file is in flight
	// (`uploads.js`'s `upload_row`) — a late arrival joins the batch, it does
	// not re-stamp the plan.
	const total = store.queue.length

	// What is on the wire right now: one record per crossing file, its own
	// bytes so far and the bytes it announced — the pool's half of the byte
	// lane. The records are their own objects, never the files, so one file
	// dropped twice is still two crossings.
	const crossing = new Set()
	const sum_of = (get) => [...crossing].reduce((n, r) => n + get(r), 0)

	// One shape for every event — the one `uploads.js`/`Upload.svelte` read.
	const report = (result) =>
		status_callback({
			result,
			done: store.done.length,
			left: store.queue.length + crossing.size,
			failed: store.failed.length,
			total,
			progress: { loaded: sum_of((r) => r.loaded), total: sum_of((r) => r.total) },
		})

	/** One file, on the wire until it lands or fails: a failure is counted
	 * and the pool carries on, never stopping the files behind it. */
	const one = async (file) => {
		const on_wire = { loaded: 0, total: 0 }
		crossing.add(on_wire)
		try {
			// upload_callback may report per-file progress via the second argument
			let result = await upload_callback(file, (loaded, file_total) => {
				on_wire.loaded = loaded
				on_wire.total = file_total
				report()
			})
			// Off the wire before the event, so the lane never counts it twice
			// — landed plus its own in-flight bytes.
			crossing.delete(on_wire)
			store.done.push(result)
			on_file?.(file, result)
			report(result)
		} catch (err) {
			crossing.delete(on_wire)
			store.failed.push(err?.toString?.() ?? "Unknown error")
			on_file?.(file, null, err)
			report()
		}
	}

	/** One worker of the pool: take the next file off the queue, cross it,
	 * take the next. A second drop's files are simply more queue, so the
	 * worker that frees up first picks them up. */
	const worker = async () => {
		while (store.queue.length) await one(store.queue.splice(0, 1)[0])
	}

	report()
	await Promise.all(Array.from({ length: UPLOAD_POOL }, worker))
	done_callback(store.done, store.failed)
	delete UPLOADS[key]
	return store.done
}

