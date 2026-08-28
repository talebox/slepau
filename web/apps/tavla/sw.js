/**
 * Minimal service worker for PWA installability.
 *
 * Strategy: network-first (passthrough). This app requires a live upstream
 * LLM server, so aggressive caching would serve stale/empty responses.
 * The SW exists solely to satisfy the installability criteria (a registered
 * service worker with a fetch handler) and to let the browser handle all
 * requests normally.
 */

self.addEventListener("install", () => {
	self.skipWaiting()
})

self.addEventListener("activate", (event) => {
	event.waitUntil(self.clients.claim())
})

// Empty fetch handler — the browser proceeds with normal network fetch.
self.addEventListener("fetch", () => {})
