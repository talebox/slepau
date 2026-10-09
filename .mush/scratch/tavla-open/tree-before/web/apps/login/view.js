/**
 * The threshold's map: which form `/login` shows for a URL, and where it
 * sends you once you're through. Pure — no `window` — so the map is
 * tested, not guessed (`view.test.js`).
 *
 * Three views, one page, no router:
 * - `login`  — the sign-in form; the default, and anything unknown.
 * - `forgot` — `/login/reset`: the one true sentence (ask an admin for a
 *              reset link — it opens here) and, for someone who still
 *              knows the old password, the change form. The old Reset
 *              tab's URL, so a bookmark still lands.
 * - `invite` — `/login/invite?i=&s=`: a link with a token. Enrollment,
 *              or an admin-minted reset link — which is the
 *              new-password-only form, no old password asked
 *              (`Invite.svelte` switches on the invite's kind).
 */

/** Only ever land on an internal path — no protocol, no `//`, no nothing. */
export function safe_path(p) {
	if (!p || !p.startsWith("/") || p.startsWith("//")) return "/";
	return p;
}

/** The view a pathname shows. Trailing slashes don't count. */
export function view_of(pathname) {
	const p = (pathname || "").replace(/\/+$/, "");
	if (p.endsWith("/invite")) return "invite";
	if (p.endsWith("/reset")) return "forgot";
	return "login";
}

/**
 * What the query carries: the landing (`?path=`, the *complete* redirect
 * target — the referrer's own pathname, prefix and all; never prepend to
 * it) and an invite link's token (`?i=&s=`).
 */
export function params_of(search) {
	const q = new URLSearchParams(search || "");
	return {
		path: safe_path(q.get("path")),
		id: q.get("i"),
		secret: q.get("s"),
	};
}
