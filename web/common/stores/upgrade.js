/**
 * **The page-session upgrade list** — the pin a stand-in leaves behind, and the
 * one antidote the browser honours.
 *
 * A rung that is still building is served as a *stand-in*: the original's bytes
 * with `no-store` and an `X-Upgrade-Eta` header saying when to look again
 * (`slepau/kurji/src/ends.rs:493-511`; the final rung is `immutable`). The
 * browser, however, reuses a same-document image by URL without consulting
 * HTTP semantics — `no-store` included — so once stand-in pixels have painted
 * under that URL, that URL means the stand-in for the whole page session,
 * whatever the network says afterwards. The antidote has the same lifetime and
 * the same shape: a *different* URL for the real bytes, a `blob:` object URL,
 * swapped into the same element. Nothing is re-created, so the old frame stays
 * up until the real one lands — a swap, not a flash.
 *
 * This list lived in `web/apps/kurji/Media.svelte`'s module block (it bought
 * the viewer out of exactly this hole), and the room's sleeve
 * (`web/apps/talebox/ScreenRow.svelte`) wears the very same canonical URLs, so
 * it is one list for the page rather than one per surface. Module-level on
 * purpose — walks recreate the viewer and the room repaints its rows; the pin
 * (and so the list) outlives both.
 *
 * **Who revokes**: nobody here except the next write. A key is replaced by
 * `record_upgrade` — which revokes the object URL it replaces — or held until
 * the page goes away (the browser reclaims its own `blob:` URLs then). The pin
 * is a claim about the *page's* memory of a URL, so its lifetime is the page's.
 */
import { writable } from "svelte/store";
// The media origin (`@utils/origin`): `key_of` takes an element's mapped URL
// back to the path the door serves, exactly as `Media.svelte`'s ask does.
import { media_path } from "../utils/origin.js";
// The door's own verdict, a `HEAD` away (`@utils/network::upgrade_eta`).
import { upgrade_eta } from "../utils/network.ts";

/** URL → object URL of the real bytes, for the page session. */
export const upgraded$ = writable(new Map());
// Keys are path+query: `currentSrc` reports absolute URLs, our src
// attributes are relative.
export const key_of = (url) => {
	// A mapped URL (`@utils/origin`) is a node path with the loopback origin
	// in front of it — the key is the *path* the door serves, so the origin
	// comes off first (`media_path`), exactly as the page's own does when the
	// browser absolutizes a relative src. The probe below (`upgrade_eta`) then
	// asks the door, which is the machine that can answer "building, come back"
	// rather than a second spelling of the same bytes.
	const raw = media_path(url);
	try {
		const u = new URL(raw, location.origin);
		return u.pathname + u.search;
	} catch {
		return raw;
	}
};
// The element's pick is whichever candidate loaded (`currentSrc`), so
// an upgrade matches if *any* candidate has one.
export const upgrade_of = (map, src, srcset) =>
	map.get(key_of(src)) ??
	(srcset
		? srcset
				.split(",")
				.map((c) => map.get(key_of(c.trim().split(/\s+/)[0])))
				.find(Boolean)
		: undefined);
export function record_upgrade(url, blob) {
	upgraded$.update((map) => {
		const key = key_of(url);
		const old = map.get(key);
		if (old) URL.revokeObjectURL(old);
		map.set(key, URL.createObjectURL(blob));
		return map;
	});
}
