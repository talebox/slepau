/**
 * Which artifact an update offer hands a member, and whether this shell can
 * take it itself.
 *
 * A desktop takes its own bundle: a node path plus `name`, and the member's
 * save sheet (`a[download]`) fetches it — `app/src-tauri/src/lib.rs`'s
 * `on_download` is the desktop's, under its own `#[cfg(desktop)]`.
 *
 * A phone's road is the release **page** — settled, not a limit. The browser
 * is where an APK is fetched and installed in the fewest steps there are: the
 * owner, 2026-10-08, first asking why the sheet is worse — *through the
 * release page hop we get the browser's click/download comfort, unless the
 * apk in-app now downloads and updates itself there's no use for it, cause
 * what I'll tell it a file to write it to then what when its done I have to
 * open Files then find the file I named and click it to update?* — and then,
 * offered the self-install road that would be the real replacement: *then
 * lets stick with browser this seems like a lot of work to replace 3 taps
 * (click to update + android apk + install apk) with 2 (click to update +
 * update)*. The app *can* fetch `/release/apk` — the bridge's save sheet
 * (`bridge.js`, `commands::download`) is its door on a phone as much as on a
 * desktop, and the WebView's own listener (`Downloads.kt`) closes every other
 * download road besides — but a page an installed app can always reach beats
 * a strip only the newest build has.
 *
 * **Self-install is declined, not owed.** Fetching into the app's own files
 * (no sheet) and handing the APK to the system installer — the app already
 * ships the `FileProvider` that would carry the URI — costs
 * `REQUEST_INSTALL_PACKAGES` in the manifest and the member granting *Install
 * unknown apps* to this app once per device, and still ends at Android's own
 * "update this app?" dialog: a device-wide permission errand, for one tap.
 * Sending a phone back to `/release/apk` is a one-line change here that would
 * make updating worse.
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
