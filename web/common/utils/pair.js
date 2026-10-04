/**
 * **The one thing a keeper hands a device**: a link and a blob carrying both
 * the family's root public key and where to dial a box.
 *
 * The shape is fixed by the app's own reader (a sibling wave teaches it), and
 * there is no second shape:
 *
 *   link  https://<box>/pair?r=<64-hex-root>&a=<address>   (repeat `a`)
 *   blob  {"root": "<64 hex>", "at": ["…"]}
 *
 * Nothing else travels — not the invite secret, not a tier, not a household.
 * A device needs the key *and* an address; on a box that lives at home only,
 * that address is its LAN one, which is why the record's `at` is the source
 * and the hostname the page is served on is not.
 *
 * `a` values are percent-encoded as any query value is; a reader using
 * `URLSearchParams` gets them back verbatim.
 */
import { host_of } from "./reach.js";

/** `{"root": "<64 hex>", "at": ["…"]}` — the pasteable half. */
export const pair_blob = (root, at = []) =>
	JSON.stringify({
		root: root ?? "",
		at: (at ?? []).map((a) => String(a ?? "").trim()).filter(Boolean),
	});

/**
 * The link half. Its authority is the box's own address (the first the record
 * lists), falling back to where the keeper's page is served from; the scheme
 * is `https` per the contract the app parses.
 */
export const pair_link = (root, at = [], origin = globalThis.location?.origin) => {
	const addrs = (at ?? []).map((a) => String(a ?? "").trim()).filter(Boolean);
	const box = host_of(addrs[0]) || host_of(origin) || "";
	const q = new URLSearchParams({ r: root ?? "" });
	for (const a of addrs) q.append("a", a);
	return `https://${box}/pair?${q}`;
};
