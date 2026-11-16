/**
 * Which artifact an update offer hands a member, and whether this shell can
 * take it itself.
 *
 * A desktop takes its own bundle: a node path plus `name`, and the member's
 * save sheet (`a[download]`) fetches it — `app/src-tauri/src/lib.rs`'s
 * `on_download` is the desktop's, under its own `#[cfg(desktop)]`.
 *
 * A phone takes the APK from the node: `/release/apk`, absolute at the node's
 * own origin (`@utils/origin::share_origin`, never `location`: in-app that is
 * the webview's) and carrying no `name`. `release.rs`'s `apk` route answers it
 * for the family's own signed build and sets
 * `Content-Disposition: talebox-<version>.apk`, so a URL whose host is not
 * `tauri.localhost` leaves the webview for the system browser
 * (`lib.rs::external`) and the browser does the download it always does —
 * notification, Files, one tap to install.
 *
 * This was the release **page** (`/web/talebox/run.html`) for a while, and the
 * page won the argument — *through the release page hop we get the browser's
 * click/download comfort* (owner, 2026-10-08) — but a deployed node answers
 * `run.html` "Nothing published on this box yet" while `/release/latest` has a
 * head, so the hop is a broken page. The owner's call (2026-11-02): back to the
 * file. The page's own bug is the page's to fix; the strip hands a phone
 * something that works today.
 *
 * **Self-install is still declined, not owed.** Fetching into the app's own
 * files (no sheet) and handing the APK to the system installer — the app
 * already ships the `FileProvider` that would carry the URI — costs
 * `REQUEST_INSTALL_PACKAGES` in the manifest and the member granting *Install
 * unknown apps* to this app once per device, and still ends at Android's own
 * "update this app?" dialog: a device-wide permission errand, for one tap.
 *
 * `{}` — nothing this machine can take — when the head carries no artifact
 * for it; the caller says so in words.
 */
export const update_offer = (target, artifacts, origin) => {
	const list = artifacts ?? []
	if (target?.includes("android")) {
		// The APK is the phone's, and the node names it for us.
		return list.some((a) => a.kind === "apk")
			? {
					href: `${origin}/release/apk`,
					how: "download",
					label: "Get it →",
				}
			: {}
	}
	const mine = list.find((a) => a.kind === "desktop" && a.target === target)
	return mine
		? {
				href: `/release/artifact/desktop/${mine.target}`,
				name: mine.name,
				how: "download",
				label: "Get it →",
			}
		: {}
}
