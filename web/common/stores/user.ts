
// The rejections are plain sentences, not markup. A door renders them into
// its loading screen with `innerHTML`, and the shell's `@comps/Gate.svelte`
// renders them as text — so the one thing they must not carry is a tag with a
// username interpolated into it.
import { writable } from "svelte/store";
import { is_admin, is_super } from "@utils/standing";

/** **Is this page anybody?** `null` until the one ask lands, then the answer
 *  `/auth/user` gave. A *screen* reads it before it draws: no session and no
 *  touchscreen is a device waiting to be paired (`Pair.svelte`, §7.9), and the
 *  gear must not flash first. */
export const logged_in$ = writable<boolean | null>(null);

export let user_claims = {};
export let user_promise = fetch("/auth/user")
	.then((r) => r.ok ? r.json() : Promise.reject(`Error ${r.status}`))
	.then((claims) => {
		Object.assign(user_claims, claims);
		const logged_in = !!claims.user && claims.user !== "public";
		logged_in$.set(logged_in);
		return { claims, logged_in }
	})
	.catch((why) => {
		logged_in$.set(false);
		throw why;
	})

/**
 * …and what the page learns *after* that one ask. `user_promise` is answered
 * once per page load, so a session that expires mid-use was never re-learned
 * — the socket just redialed forever (robustness 2026-09-06, WEB-4). Now a
 * socket home keeps refusing asks `/auth/user` once, and a 401 lands here:
 * `true` until any socket opens again. The shell reads it into the machine's
 * hue and offers the way back in (`login()`); a sign-in is a page load, and
 * this file asks afresh. Lives in `@stores/status` so the socket can write it
 * without importing this module's fetch.
 */
export { signed_out$ } from "./status.ts"

export let user_assert_logged_in = () => user_promise.then(u =>
	u.logged_in ?
		Promise.resolve(`Hello ${u.claims.user} (ʘ‿ʘ)╯`)
		: Promise.reject("You're not logged in (⊙_⊙')")
)
export let user_assert_admin = () => user_promise.then(u =>
	is_admin(u.claims) ?
		Promise.resolve(`Hello ${u.claims.user} (ʘ‿ʘ)╯`)
		: Promise.reject(`${u.claims.user} isn't an admin (⊙_⊙')`)
)
export let user_assert_super = () =>  user_promise.then(u =>
	is_super(u.claims) ?
		Promise.resolve(`Hello ${u.claims.user} (ʘ‿ʘ)╯`)
		: Promise.reject(`${u.claims.user} isn't the super (⊙_⊙')`)
)
