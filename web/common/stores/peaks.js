/**
 * **The sound's numbers, once** — an audio's peaks, fetched per record and kept
 * for the page session.
 *
 * `GET /kurji/kurji/{id}/peaks` answers `{v, buckets, secs, scale, peaks}` (see
 * `@utils/peaks`), or `202 + Retry-After` while the build is queued, or `404`
 * when the record has no peaks to give. This store is the one place that door
 * is spoken to: components ask [`peaks_of`] and draw whatever comes back.
 *
 * **One ask per record.** A chat runs several strips of the same voice note at
 * once (a note, its card in a walk, the viewer), and the build behind a `202` is
 * one job on the server: a second ask buys the same wait and the same bytes. So
 * there is an in-memory `Map` of answers and a second `Map` of in-flight
 * promises — the second strip joins the first's.
 *
 * **`null` is an answer, not an error.** A cold record, a `404`, a payload this
 * client cannot read: all of them are a sound whose face cannot be drawn yet,
 * and the face that draws for it is a flat hairline over a transport that still
 * plays (`@comps/Waveform`). Nothing waits on this store — no spinner, no
 * placeholder, no blocked play button.
 *
 * Failures are **not** remembered: the answer is cached, the absence is not, so
 * a record whose peaks land the moment the service is restarted is asked again
 * by the next strip that mounts instead of wearing a hairline for the session.
 * A grid of cold sounds therefore asks once per tile, which is what the poster
 * door has always cost.
 */
import { unpack } from "../utils/peaks.js";
import { record_id } from "../utils/record.js";

/** The record route, as every other door in this product spells it. */
export const PEAKS_DOOR = "/kurji/kurji";

/** How many times a `202` may be waited out before the face stays flat — a
 *  build that never lands must not become a polling loop. */
export const ATTEMPTS = 4;

/** The wait a `202` names when it names none, and the ceiling on any it does:
 *  a door that says "ten minutes" is not a door a tile sits on. */
export const WAIT_DEFAULT = 2;
export const WAIT_CAP = 30;

export const peaks_url = (id) => `${PEAKS_DOOR}/${encodeURIComponent(id)}/peaks`;

/**
 * The record a sound's `src` names — `/kurji/kurji/{id}` (a bare body, an audio
 * transcode) or `/kurji/{id}` (a markdown picture's route), with or without a
 * query. `null` for everything else: a `blob:`, a stream, a hotlink — a body
 * this store has no door to ask about.
 *
 * The parse itself is `@utils/record`'s, once for the whole client
 * (`@stores/sound`'s `id`, a strip's "is this mine?"); this name is kept because
 * this store's callers — and its cells — have always asked it here.
 */
export { record_id as id_of };

/** answered records: id → `{peaks, secs}` */
const cache = new Map();
/** records being asked: id → the one promise (two strips never both ask) */
const flight = new Map();

const sleep = (ms) => new Promise((yes) => setTimeout(yes, ms));

/** The seconds a `202` asks us to wait — `WAIT_DEFAULT` when it says nothing
 *  we can read, clamped to `[0, WAIT_CAP]` when it does (`0` is honoured: a
 *  door may mean "ask again now", and `ATTEMPTS` is what bounds the loop). */
function wait_of(r) {
	const raw = r?.headers?.get?.("retry-after");
	const n = raw == null || raw === "" ? NaN : Number(raw);
	return Number.isFinite(n) ? Math.min(Math.max(n, 0), WAIT_CAP) : WAIT_DEFAULT;
}

/** The payload, or `null` for one this client will not draw: a version it does
 *  not know, a scale it cannot read, a bucket count the bytes do not match. */
function read(body) {
	if (body?.v !== 1 || body?.scale !== "sqrt-peak") return null;
	if (typeof body.peaks !== "string") return null;
	const peaks = unpack(body.peaks, Number(body.buckets));
	const secs = Number(body.secs);
	return { peaks, secs: Number.isFinite(secs) && secs > 0 ? secs : 0 };
}

/** One record, waited out: the numbers, or `null`. */
async function ask(id) {
	const url = peaks_url(id);
	for (let tries = 0; tries < ATTEMPTS; tries++) {
		let r;
		try {
			r = await globalThis.fetch(url, { headers: { accept: "application/json" } });
		} catch {
			// Offline, a CORS wall, a bridge that threw: not this record's verdict
			return null;
		}
		if (r.status === 202) {
			await sleep(wait_of(r) * 1000);
			continue;
		}
		if (!r.ok) return null;
		try {
			return read(await r.json());
		} catch {
			return null;
		}
	}
	return null;
}

/**
 * `{peaks, secs}` for a record — its bytes and the length they were built at —
 * or `null`. Always a promise; never throws; one ask per id in flight.
 */
export function peaks_of(id) {
	const key = String(id ?? "");
	if (!key) return Promise.resolve(null);
	if (cache.has(key)) return Promise.resolve(cache.get(key));
	if (flight.has(key)) return flight.get(key);
	const p = ask(key)
		// never: a door that throws where we did not look is still one flat face
		.catch(() => null)
		.then((v) => {
			flight.delete(key);
			if (v) cache.set(key, v);
			return v;
		});
	flight.set(key, p);
	return p;
}
