/**
 * Mounts the svelte app
 */

import App from "./App.svelte"

// Mount app
const app = new App({
	target: document.getElementById("app"),
	props: {}
})

// Register service worker for PWA installability.
// Parcel 2 recognizes new URL('./sw.js', import.meta.url) and emits sw.js
// as a standalone file (not bundled into the main JS).
if ("serviceWorker" in navigator) {
	const swUrl = new URL("./sw.js", import.meta.url)
	window.addEventListener("load", () => {
		navigator.serviceWorker.register(swUrl).catch((err) => {
			console.warn("Service worker registration failed:", err)
		})
	})
}
