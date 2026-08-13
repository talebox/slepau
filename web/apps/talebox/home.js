/**
 * Mounts the svelte app
 */
import Home from "./Home.svelte"
import HomeLocal from "./HomeLocal.svelte"
import GuestFed from "./GuestFed.svelte"
import SyncStatus from "@comps/SyncStatus.svelte"
import { user_promise } from "@stores/user"

// A logged-in visit quietly bounces to the shell. The guest door renders
// unchanged for everyone else — whoami resolves with logged_in: false for a
// guest, so nothing here fires for them (docs/ui/plan.md, "byte-stable").
user_promise.then((u) => {
	if (u.logged_in) location.replace("/app");
});

const appEl = document.getElementById("app");
appEl.style.opacity = 1;
const app = new Home({
	target: appEl,
	// the door pose: the train's teeth run from the very top edge and fade
	// out at the bottom, into the pitch below
	props: { door: true }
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

// The federation still: the fictional family, drawn by the same component
// auth's panel uses (docs/ui/federation.md, D). Fictional and gate-free, so
// unlike every other strip on this page a guest is exactly who it is for.
const fedEl = document.getElementById("app-fed");
if (fedEl) {
	new GuestFed({ target: fedEl })
}

// The safety screen used to mount here. It doesn't any more: this page is the
// *guest* door, and a guest is exactly who its capability gate refuses. The
// member who could read it is bounced to /app above, where it is a strip on
// the home island — one screen, one copy (docs/ui/plan.md, rule 3).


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
