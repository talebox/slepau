/**
 * Mounts the svelte app.
 *
 * The machine draws a gear per island this box *carries*, and it learns that
 * from `HOSTS` — which the front door writes for a real page and nobody writes
 * here, so it drew a bare ring and nothing in it. Same seed the chrome
 * playground uses: the four islands a stock box ships.
 */
globalThis.HOSTS ??= Object.fromEntries(
	["auth", "chunk", "media", "vreji"].map((n) => [n, { href: `/${n}/` }])
)

import Index from "./Index.svelte"

const app = new Index({
	target: document.getElementById("app")
})
