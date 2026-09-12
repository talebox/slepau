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
export const node_origin = () => cached_box_origin
