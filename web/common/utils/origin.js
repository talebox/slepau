/**
 * Which origin goes into a link that leaves this device.
 *
 * In a browser that's the page's own origin. Inside the Talebox app it is
 * not: the page lives on the webview's origin (`tauri://localhost`, or
 * `http://tauri.localhost` on Android), and a share link built from that is
 * a link nobody else can open. The one address someone else can reach is
 * the configured node's.
 *
 * The node is asked for once, at module load, and cached — `share_origin()`
 * stays synchronous so clipboard writes keep running inside the user
 * gesture that allowed them.
 */

let cached_node_origin = null

const bridge = globalThis.__talebox__
if (bridge?.invoke) {
	Promise.resolve(bridge.invoke("node_get"))
		.then((info) => {
			// `node` is null until one is configured; tolerate that and any
			// shape we don't recognize — the fallback below stays honest.
			if (info?.node) cached_node_origin = new URL(info.node).origin
		})
		.catch(() => {})
}

/**
 * The origin a link *someone else* can open: the node's when inside the
 * app, the page's otherwise.
 */
export const share_origin = () => cached_node_origin ?? location.origin

/**
 * The node's origin as the app knows it — `null` in a browser, and in the
 * app before a node is configured (or before the bridge answers). For
 * callers that need to know whether the answer came from the node, rather
 * than just wanting a usable origin.
 */
export const node_origin = () => cached_node_origin
