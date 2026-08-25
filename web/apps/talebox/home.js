/**
 * Mounts the svelte app
 */
import Home from "./Home.svelte"
import HomeLocal from "./HomeLocal.svelte"
import SyncStatus from "@comps/SyncStatus.svelte"
import { user_promise } from "@stores/user"

// A logged-in *arrival* quietly bounces to the shell: opening the site is
// opening your machine (docs/ui/plan.md). But a *visit* stays — a member who
// clicked their way here (the home island's "front page" strip, run.html's
// "← Home") is here on purpose, and bouncing them made the pitch unreachable
// to the very people sharing it. Same-origin referrer is the difference.
// The guest door renders unchanged for everyone else — whoami resolves with
// logged_in: false for a guest, so nothing here fires for them ("byte-stable").
user_promise.then((u) => {
	if (!u.logged_in) return;
	if (!document.referrer.startsWith(location.origin)) {
		return location.replace("/app");
	}
	// Staying, so the chrome must not lie: the sign-in handle (both the static
	// one and HomeLocal's, mounted above) becomes the way back in.
	for (const a of document.querySelectorAll(".sign-in a")) {
		a.textContent = "Open your Talebox →";
		a.setAttribute("href", "/app");
	}
});

// Each door only keeps its own sections. `data-when="hosted|local"` in
// home.html declares who a section belongs to; no attribute means both.
// Removing (not hiding) keeps the CSS sibling-divider logic honest.
const mode = globalThis.URL_IS_LOCAL ? "local" : "hosted";
for (const el of document.querySelectorAll("[data-when]")) {
	if (el.dataset.when !== mode) el.remove();
}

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

// The safety screen used to mount here. It doesn't any more: this page is the
// *guest* door, and a guest is exactly who its capability gate refuses. The
// member who could read it is bounced to /app above, where it is a strip on
// the home island — one screen, one copy (docs/ui/plan.md, rule 3).


// On your own box the celebration section is still in the DOM (the hosted
// pitch was removed above); fill it.
const localEl = document.getElementById("app-local");
if (localEl) {
	new HomeLocal({ target: localEl })
}
