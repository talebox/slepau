/**
 * Mounts the svelte app
 */
import Home from "./Home.svelte"
import HomeLocal from "./HomeLocal.svelte"
import Safety from "./Safety.svelte"
import SyncStatus from "@comps/SyncStatus.svelte"

const appEl = document.getElementById("app");
appEl.style.opacity = 1;
const app = new Home({
	target: appEl
})

// The honesty widget. This page holds no socket, so with no app bridge it has
// nothing honest to say and renders nothing at all.
const syncEl = document.getElementById("app-sync");
if (syncEl) {
	new SyncStatus({
		target: syncEl,
		props: { watching_socket: false }
	})
}

// The safety screen. Its data is capability-gated (`status:read`), and
// the component renders nothing when the fetch is refused — so a guest
// sees the same front door they always did, and the family sees whether
// their data is safe.
const safetyEl = document.getElementById("app-safety");
if (safetyEl) {
	new Safety({ target: safetyEl })
}

if (
	globalThis.URL_IS_LOCAL
) {
	const appEl = document.getElementById("app-local");
	while (appEl.firstChild) {
		appEl.removeChild(appEl.firstChild)
	}
	const app = new HomeLocal({
		target: document.getElementById("app-local")
	})
}
