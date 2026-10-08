/**
 * Which artifact an update offer hands a member, and whether this shell can
 * take it itself.
 *
 * A desktop takes its own bundle: a node path plus `name`, and the member's
 * save sheet (`a[download]`) fetches it — `app/src-tauri/src/lib.rs`'s
 * `on_download` is the desktop's, under its own `#[cfg(desktop)]`.
 *
 * A phone's road is the release **page**, and that is a choice now, not a
 * limit. `/release/apk` is a node path: the bridge's save sheet
 * (`bridge.js`, `commands::download`) is its door, on a phone as much as on
 * a desktop, and the Android WebView's own listener (`Downloads.kt`) closes
 * every other download road besides. The page stays the offer because an
 * APK already on a phone can reach it without this build's strip, and it
 * is where the member fetches and installs the APK in one familiar place.
 * Sending a phone back to `/release/apk` is a one-line change here, and the
 * owner's to make.
 *
 * The page is absolute at the node's own origin (`@utils/origin::share_origin`,
 * never `location`: in-app that is the webview's), and carries no `name` —
 * so no `download` attribute. An absolute URL whose host is not
 * `tauri.localhost` leaves the webview for the system browser
 * (`lib.rs::external`), and the browser is where the page belongs.
 *
 * `/web/talebox/run.html` is that page wherever the node is behind: the
 * built-in front door answers `/web/<rest>` off the dist
 * (`slepau/talebox/src/web.rs`'s table), and an nginx lane aliases `/web/`
 * at the whole dist — which is why `release.rs::nothing_here` names this
 * exact path in the sentence it hands a phone.
 *
 * `{}` — nothing this machine can take — when the head carries no artifact
 * for it; the caller says so in words.
 */
export const update_offer = (target, artifacts, origin) => {
	const list = artifacts ?? []
	if (target?.includes("android")) {
		// The APK is the phone's, but the app can't fetch it — the page can.
		return list.some((a) => a.kind === "apk")
			? {
					href: `${origin}/web/talebox/run.html`,
					how: "browser",
					label: "Open the release page →",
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
