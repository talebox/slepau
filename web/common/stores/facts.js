/**
 * **A record's facts, once** — the one ask that says what a media *is*, kept
 * for the page session.
 *
 * `GET /kurji/kurji/{id}/facts` answers
 * `{id, name, kind, mime, bytes, duration, width, height, pages, poster,
 * peaks: {built}, transcript: {built}, public}` (`slepau/kurji/src/ends.rs`'s
 * `Facts`). It is the door the owner asked for — *a door that answers the basic
 * necessities of every media to be properly shown in any kind of player* — and
 * it answers only what the box already knows: no field is a build, and `peaks`
 * / `transcript` are the *presence* of an artifact, so a client can decide
 * whether asking is worth a round trip.
 *
 * **The one source of a record's name.** Everything that used to compose one —
 * a note's fallback `<a>` words (the record's id), an attachment's uploader
 * word (also the id, for anything that arrived through a note) — is a guess;
 * the record's own stored filename is the fact. `morning_song.wav` is what a
 * player shows and what a save lands as, and an id is never a name.
 *
 * **One ask per record.** A chat runs several strips of the same voice note at
 * once, a card and its lightbox ask together, and a served page's pill asks for
 * the very record the message body already named. So there is an in-memory
 * `Map` of answers and a second `Map` of in-flight promises — the second caller
 * joins the first's ask.
 *
 * **`null` is an answer, not an error.** A `404` (a record nobody holds, or one
 * a guest may not read), a payload this client cannot read, an unreachable
 * door: all of them are "no facts", and every reader here has a fallback that
 * is *today's* behaviour. Nothing waits on this store.
 *
 * Failures are **not** remembered, but a **refusal is an answer** — the same
 * discipline as `@stores/peaks`: a `404` (a record nobody holds, or one a guest
 * may not read) is the session's memory of "no such record", so a screen that
 * echoes every couple of seconds asks once and not once per beat. An
 * unreachable door or a payload this client cannot read is not a verdict, and
 * the next mount asks again — a record published a moment ago answers the guest
 * who asked before that on the next mount instead of wearing the id for the
 * session.
 *
 * **The `HEAD`s are the next deletion.** Three readers still probe the record
 * door's headers for facts this store now answers — tavla's `lib/kinds.js`,
 * `lib/sizes.js` and `lib/inline_sizes.js` (a `HEAD` per id for
 * `X-MEDIA-WIDTH`/`-HEIGHT`/`X-DOC-PAGES` and the `Content-Type`), and the
 * client's own poster key (`@utils/media::poster_q`). They are deliberately
 * left alone here: a request-census audit is deciding what goes, so this door
 * is additive until that lands and nothing asks it for a second time.
 */
import { record_id } from "../utils/record.js";
import { poster_at } from "../utils/media.js";

/** The record route, as every other door in this product spells it. */
export const FACTS_DOOR = "/kurji/kurji";

/** **The names in the markup are not names.** A note's formatter emits a
 *  fallback `<a>` whose words are the record's id, and a chat's attachment
 *  carries the uploader's word — which, for anything that arrived as a note's
 *  inline media, is that same id. So a candidate that *is* the record's id is
 *  the absence of a name, and the caller falls through to the next rung. */
export const as_named = (candidate, rid) => {
	const s = String(candidate ?? "").trim();
	if (!s) return "";
	return rid && s === String(rid) ? "" : s;
};

export const facts_url = (id) => `${FACTS_DOOR}/${encodeURIComponent(id)}/facts`;

/** The record a body's `src` names — `/kurji/kurji/{id}` or `/kurji/{id}`, with
 *  or without a query. Re-exported because this store's callers and its cells
 *  have always asked `@stores/peaks` for it, and the parse is one file's
 *  (`@utils/record`). */
export { record_id as id_of };

/** answered records: id → the facts, or [`MISS`] */
const cache = new Map();
/** records being asked: id → the one promise (two strips never both ask) */
const flight = new Map();

/** **The door's refusal, remembered** — a sentinel rather than `null`, because
 *  `null` is also "this ask failed on our side, ask again". */
const MISS = Symbol("no such record");

/** The payload, or `null` for one this client will not trust: a body that is
 *  not an object, a name that is not a string, a family it cannot name. The
 *  door's own shape is the contract (`ends.rs::Facts`); anything else is a
 *  version of the door this client does not know, which is the same `null` a
 *  `404` is. */
function read(body) {
	if (!body || typeof body !== "object" || Array.isArray(body)) return null;
	if (typeof body.name !== "string" || typeof body.kind !== "string") return null;
	const num = (v) => (typeof v === "number" && Number.isFinite(v) ? v : null);
	const built = (v) => ({ built: !!v?.built });
	return {
		name: body.name,
		kind: body.kind,
		mime: typeof body.mime === "string" ? body.mime : "",
		bytes: num(body.bytes),
		duration: num(body.duration),
		width: num(body.width),
		height: num(body.height),
		pages: num(body.pages),
		poster: typeof body.poster === "string" && body.poster ? body.poster : null,
		peaks: built(body.peaks),
		transcript: built(body.transcript),
		public: !!body.public,
	};
}

/** One record: the facts, `MISS` for a record the door refused, `null` for an
 *  ask that did not get an answer (offline, a payload we cannot read). */
async function ask(id) {
	let r;
	try {
		r = await globalThis.fetch(facts_url(id), { headers: { accept: "application/json" } });
	} catch {
		// Offline, a CORS wall, a bridge that threw: not this record's verdict
		return null;
	}
	// **A refusal is the record's own answer** — no such record, an id this
	// door cannot parse, one nobody may read.
	if (r.status === 400 || r.status === 404) return MISS;
	if (!r.ok) return null;
	try {
		return read(await r.json());
	} catch {
		return null;
	}
}

/**
 * A record's facts — `{name, kind, mime, bytes, duration, width, height, pages,
 * poster, peaks, transcript, public}` — or `null`. Always a promise; never
 * throws; one ask per id in flight, one answer per id remembered — a refusal
 * included.
 *
 * `poster` is the **URL** the record's cover lives at: the door answers the
 * *key* (a fact about where it is built), and this store joins it to the record
 * (`@utils/media::poster_at`) — a bare key handed to an element's `poster` is a
 * relative path and no cover at all (the owner's report, 2026-11-02).
 */
export function facts_of(id) {
	const key = String(id ?? "");
	if (!key) return Promise.resolve(null);
	if (cache.has(key)) {
		const v = cache.get(key);
		return Promise.resolve(v === MISS ? null : v);
	}
	if (flight.has(key)) return flight.get(key);
	const p = ask(key)
		// never: a door that throws where we did not look is still "no facts"
		.catch(() => null)
		.then((v) => {
			flight.delete(key);
			if (v === MISS) {
				cache.set(key, MISS);
				return null;
			}
			if (!v) return null;
			// **The door names the key; a player wears a URL** (`poster_at`). A
			// reader that hands this answer's `poster` on uncomposed is handing an
			// element a bare `type=…&max=…`, which resolves as a relative path and
			// loads no cover at all — so the join happens here, once, where the
			// record's own id is still in hand.
			const facts = { ...v, poster: poster_at(key, v.poster) };
			cache.set(key, facts);
			return facts;
		});
	flight.set(key, p);
	return p;
}
