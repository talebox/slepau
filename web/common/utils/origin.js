/**
 * Which origin goes into a link that leaves this device.
 *
 * In a browser that's the page's own origin. Inside the Talebox app it is
 * not: the page lives on the webview's origin (`tauri://localhost`, or
 * `http://tauri.localhost` on Android), and a share link built from that is
 * a link nobody else can open. The one address someone else can reach is
 * the current box of the family the shell is standing in — `family_get`'s
 * `at`, which is `last_good` first and the record's first road otherwise.
 *
 * The family is asked for once, at module load, and cached — `share_origin()`
 * stays synchronous so clipboard writes keep running inside the user
 * gesture that allowed them.
 */

let cached_box_origin = null

const bridge = globalThis.__talebox__
if (bridge?.family) {
	Promise.resolve(bridge.family())
		.then((info) => {
			// `at` is null until a family's record names a box; tolerate that
			// and any shape we don't recognize — the fallback below stays honest.
			if (info?.at) cached_box_origin = new URL(info.at).origin
		})
		.catch(() => {})
}

/**
 * The origin a link *someone else* can open: the family's current box when
 * inside the app, the page's otherwise.
 */
export const share_origin = () => cached_box_origin ?? location.origin

/**
 * The family's current box as the app knows it — `null` in a browser, and in
 * the app before a family is booted (or before the bridge answers). For
 * callers that need to know whether the answer came from the family, rather
 * than just wanting a usable origin.
 */
export const box_origin = () => cached_box_origin

/**
 * **Where a media element must point.**
 *
 * A picture, a sound, a video and a document are not documents to read into
 * memory: inside the app their `src` used to be a node path (`/kurji/…`) and
 * the webview's custom-scheme door served it — the whole body buffered, a
 * range capped at 4 MiB, and no `content-length` at all. So an `<audio>`
 * stopped at the first window and could not be scrubbed, because it had no
 * length to scrub into.
 *
 * The core now answers the same paths on a **loopback HTTP origin** and hands
 * its address over as `__talebox__.media_origin` — `"http://127.0.0.1:<port>
 * /m/<32 hex>"` while it is up, `""` while it is not, and absent in a plain
 * browser. A node path prefixed with it is the same bytes over real HTTP:
 * streaming, ranges, lengths, and the buffering kept on the other side of a
 * socket where it belongs.
 *
 * Read **live**, never cached at import: the origin comes up with the core,
 * which is after this module is first evaluated, and a constant here would be
 * the empty one for the whole page session.
 */
export const media_origin = () => {
	const origin = globalThis.__talebox__?.media_origin
	return typeof origin === "string" ? origin : ""
}

/** A path the node's services serve: rooted, and not `//` — that spelling is a
 *  protocol-relative *host*, and it belongs to somebody else. */
const is_node_path = (s) => s.startsWith("/") && !s.startsWith("//")

/**
 * **An absolute URL of our own door is a node path in a coat.** A link
 * `share_origin()` built (`https://box.example/kurji/…`, the one shape that
 * function exists to write) is the same bytes as the path it carries, and an
 * element handed that string is asking the same node — so it is mapped too,
 * deliberately: same picture, real HTTP, no round trip through whatever the
 * box's own front is. Every path of that origin maps, because the box and the
 * loopback are one node: the loopback serves the paths the box's door serves,
 * so the origin is the only thing that has to change.
 *
 * A *foreign* origin never maps: a hotlink, the play room's own stage, a link
 * to somebody else's box are not ours to rewrite.
 */
function own_path(url) {
	// `share_origin()`'s value, computed here rather than called: that function
	// reads `location` unguarded, and this file is imported by plain `node
	// --test` too (`@utils/origin` has no DOM there).
	const door = cached_box_origin ?? globalThis.location?.origin
	if (!door || !url.startsWith(door + "/")) return null
	const rest = url.slice(door.length)
	return is_node_path(rest) ? rest : null
}

/**
 * **The URL an element should carry** for `path`: the media origin in front of
 * a node path, and the value untouched for everything that is not one —
 * `blob:` (bytes we already hold), `data:`, an `http(s)://` URL of another
 * host, an empty string, `undefined`. With no origin (a plain browser, or the
 * app before the core's listener is up) nothing is mapped at all: the page's
 * own door is what a browser has, and a relative path is what it wants.
 *
 * Idempotent on purpose — a value already carrying the media origin is
 * returned as it stands, so a URL may pass through here twice (a tile's own
 * `poster` and the store that puts it on the one element) without the origin
 * becoming a node path of its own.
 */
export function media_url(path) {
	if (typeof path !== "string" || !path) return path
	const origin = media_origin()
	if (!origin) return path
	if (path.startsWith(origin + "/")) return path
	if (is_node_path(path)) return origin + path
	const own = own_path(path)
	return own ? origin + own : path
}

/**
 * **The door's own spelling of an element URL** — the inverse of [`media_url`],
 * for the asks that are not an element's. A `HEAD` for a build's status, a
 * `fetch` for a cover's bytes: those ride the door, where the shell's patched
 * transport is what answers them (the loopback exists for media *elements*,
 * which is exactly the road a `fetch` does not need). So a URL an element
 * reported back — `currentSrc`, `img.src` — comes home to its path first.
 *
 * Anything that is not one of ours is returned as it stands: a `blob:` the
 * element is holding, a foreign host, the empty origin.
 */
export function media_path(url) {
	if (typeof url !== "string") return url
	const origin = media_origin()
	return origin && url.startsWith(origin + "/") ? url.slice(origin.length) : url
}

/**
 * The same mapping over a `srcset` — every candidate's URL, its descriptor
 * (`1000w`, `2x`) left exactly where it stood, because that is what the
 * browser picks by. Empty in, empty out: `undefined` and `""` are how a
 * caller says "no ladder" (`Media.svelte`'s upgraded candidates), and they
 * must stay that, not become an empty attribute.
 *
 * Split on commas like `Media.svelte`'s own upgrade matcher does: the
 * candidates we build are `url Ww`, and a `data:` URL — the one kind that may
 * carry a comma — is left untouched by [`media_url`] anyway.
 */
export function media_srcset(srcset) {
	if (!srcset || !media_origin()) return srcset
	return String(srcset)
		.split(",")
		.map((candidate) => {
			const [url, ...descriptor] = candidate.trim().split(/\s+/)
			return url ? [media_url(url), ...descriptor].join(" ") : ""
		})
		.filter(Boolean)
		.join(", ")
}
