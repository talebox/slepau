/**
 * **The record a URL names** — one parse, one module.
 *
 * A record has several spellings in this product, and every one of them is a
 * different string for the same bytes:
 *
 *   `/kurji/kurji/{id}`                        the bare body (kurji's route)
 *   `/kurji/kurji/{id}?type=audio/mpeg`        a rendition the planner built
 *   `/kurji/kurji/{id}?type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k`
 *                                              the twins' video ask
 *                                              (`slepau/chunk/src/format.rs`)
 *   `/kurji/{id}?type=image/webp&max=1000_2`   a picture's route and rung
 *   `https://box.example/kurji/kurji/{id}`     …and all of them absolute, as
 *                                              often as not
 *
 * So a URL is **not** an identity: `@stores/sound` keeps an `id` beside its
 * `src` for exactly this reason, and every "is this mine?" test compares the
 * record, never the string (a strip that compared strings drew a sound playing
 * from a conversation as paused `0:00` in the record's own viewer).
 *
 * `null` for everything kurji does not serve — a `blob:` still uploading, an
 * `sse` stream, a foreign hotlink — which is a caller's cue to fall back to the
 * `src` it has.
 *
 * The `(?:kurji/)?` and the trailing `[/?#]` are not decoration: the peaks door
 * hangs off the same route (`/kurji/kurji/{id}/peaks`), so the record is the
 * segment before the query, the fragment **or** the next step of the path.
 */
export function record_id(src) {
	const m = /\/kurji\/(?:kurji\/)?([^/?#]+)(?:[/?#]|$)/.exec(String(src ?? ""))
	return m ? decodeURIComponent(m[1]) : null
}
