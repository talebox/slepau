/**
 * One question, asked from two places: is this shell the build the node
 * published? The home island's passive update strip and the account page's
 * "Check for updates" button both run this exact comparison — `app_info()`
 * (what we are) against the node's `/release/latest` (what's out).
 *
 * Resolves to:
 *   undefined — can't say: a browser with no shell telling us what build
 *               we are, nothing ever published, or nobody home. Callers stay
 *               quiet or say so; this never throws.
 *   { current: true,  version, running, target }
 *   { current: false, version, running, target, href?, name?, how?, label? }
 *
 * `href`/`how`/`label` are what the offer hands the member and what it does
 * (`update_offer`): a desktop's own bundle to download, or — on a phone —
 * the node's release page to open in the browser (a deliberate road, not a
 * limit: the app can save a node-path download; `update_offer.js`). A
 * release that doesn't carry our platform still answers — it just has
 * nothing to hand over. **No self-install**: downloading is the member's
 * step.
 */
import { app_info } from "@stores/bridge"
import { fetchE } from "./network"
import { share_origin } from "./origin"
import { update_offer } from "./update_offer"

export const check_update = async () => {
	const me = await app_info()
	if (!me) return undefined
	const rel = await fetchE("/release/latest")
		.then((r) => r.json())
		.catch(() => undefined)
	if (!rel) return undefined
	const base = { version: rel.version, running: me.version, target: me.target }
	if (rel.version === me.version) return { ...base, current: true }
	// `share_origin` is the node's door, never `location` — in-app that is the
	// webview's, and a page link built from it would open inside the app.
	return {
		current: false,
		...base,
		...update_offer(me.target, rel.artifacts, share_origin()),
	}
}

/** A Linux desktop triple — the machines the box's Arch repo can keep current. */
export const linux_desktop = (target) =>
	!!target && target.includes("linux") && !target.includes("android")

/**
 * The pacman.conf lines that make the box this machine's update channel.
 * `origin` is the node's door — build it with `share_origin()`, never
 * `location` (in-app that's the webview's).
 *
 * **`SigLevel` is not optional to print.** Arch ships
 * `SigLevel = Required DatabaseOptional` in `[options]`, and a repo stanza
 * without a level of its own inherits it — so pacman demands a detached PGP
 * signature per package, asks the node for `<pkg>.pkg.tar.zst.sig`, gets the
 * 404 (the household repo has no PGP key, docs/talebox_release.md) and dies
 * with `failed to commit transaction (unexpected error)` on every upgrade.
 * `Never` is the honest level for an unsigned repo: pacman never asks for a
 * signature it was never going to get. The trust here is the box's own TLS
 * plus the root-signed head, checked by address before a byte leaves it.
 */
export const pacman_snippet = (origin) =>
	`[talebox]\nSigLevel = Never\nServer = ${origin}/release/arch`
