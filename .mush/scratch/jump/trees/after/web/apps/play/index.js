/**
 * Mounts the svelte app.
 *
 * The machine draws a gear per island this box *carries*, and it learns that
 * from `HOSTS` — which the front door writes for a real page and nobody writes
 * here. So the sandbox says which islands it is pretending to have. The four
 * are the four a stock box ships (docs/ui/chrome.md's tooth counts).
 */
globalThis.HOSTS ??= Object.fromEntries(
	["auth", "chunk", "kurji", "vreji"].map((n) => [n, { href: `/${n}/` }])
)

import Index from "./Index.svelte"

const app = new Index({
	target: document.getElementById("app")
})
