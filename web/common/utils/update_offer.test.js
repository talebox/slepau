/**
 * What an update offer hands a member, and whether the shell can take it
 * (`update_offer.js`).
 *
 * The cells are the two machines that answer differently — a phone and a
 * desktop — and the one case with nothing to hand over. The phone's cell is
 * the ask: a file off the node's `/release/apk`, absolute at the node's own
 * origin and with no `name`, so no `download` attribute and the app's
 * `on_navigation` hands it to the system browser, which downloads the APK the
 * server names (`release.rs`'s `Content-Disposition`). The release page was
 * there for a while; it answers "Nothing published on this box yet" on a
 * deployed node, so the owner sent the strip back to the file.
 *
 * The URL leaves the webview by the shell's own tested rule, not ours:
 * `app/src-tauri/src/lib.rs`'s `external()` sends every `http(s)` URL whose
 * host is not `tauri.localhost` to the browser
 * (`a_foreign_page_or_a_deep_link_is_the_browsers_business` pins a
 * node-origin address doing exactly that). The cell below keeps the one
 * thing our side owns true: the APK URL is not at the webview's origin.
 */
import { test } from "node:test";
import assert from "node:assert/strict";

import { update_offer } from "./update_offer.js";

/** `@utils/demo`'s published release, trimmed to the artifacts that decide. */
const ARTIFACTS = [
	{ kind: "apk", target: "android", name: "talebox.apk", bytes: 18874312 },
	{
		kind: "desktop",
		target: "x86_64-unknown-linux-gnu",
		name: "talebox-app-0.4.0-1-x86_64.pkg.tar.zst",
		bytes: 42117632,
	},
	{ kind: "arch", target: "x86_64", name: "talebox.db", bytes: 537 },
];

const ORIGIN = "http://192.168.1.20:4000";

test("a phone is handed the APK itself, off the node", () => {
	const offer = update_offer("aarch64-linux-android", ARTIFACTS, ORIGIN);
	assert.equal(offer.href, `${ORIGIN}/release/apk`);
	assert.equal(offer.how, "download");
	// No `name` is what leaves `download` off the anchor: our name would be a
	// guess, and the node already sends the right one as
	// `Content-Disposition: talebox-<version>.apk`.
	assert.equal(offer.name, undefined, "no artifact name, so no download attribute");
	assert.match(offer.label, /get it/i);
});

test("the APK URL is at the node, not the webview", () => {
	const offer = update_offer("aarch64-linux-android", ARTIFACTS, ORIGIN);
	const url = new URL(offer.href);
	assert.equal(url.origin, ORIGIN, "the node's own origin, absolute");
	assert.notEqual(url.host, "tauri.localhost", "so `external()` lets it out");
	assert.equal(url.pathname, "/release/apk", "the one URL a phone needs");
});

test("a desktop keeps its own bundle, relative, to save", () => {
	const offer = update_offer("x86_64-unknown-linux-gnu", ARTIFACTS, ORIGIN);
	assert.equal(
		offer.href,
		"/release/artifact/desktop/x86_64-unknown-linux-gnu",
	);
	assert.equal(offer.name, "talebox-app-0.4.0-1-x86_64.pkg.tar.zst");
	assert.equal(offer.how, "download");
	assert.match(offer.label, /get it/i);
	// Relative on purpose: it rides the webview's own save sheet, not the
	// browser. Only the phone's road becomes an absolute hop out.
	assert.ok(offer.href.startsWith("/release/"), "a node path, not an origin");
});

test("a release with nothing for this machine hands over nothing", () => {
	// A phone with a release that carries no APK.
	assert.deepEqual(update_offer("aarch64-linux-android", [
		{ kind: "node", target: "x86_64-unknown-linux-gnu", name: "talebox" },
	], ORIGIN), {});
	// A desktop with a release that carries no bundle for its triple.
	assert.deepEqual(update_offer("aarch64-apple-darwin", ARTIFACTS, ORIGIN), {});
	// No shell telling us what we are (a browser): nothing to compare.
	assert.deepEqual(update_offer(undefined, ARTIFACTS, ORIGIN), {});
});
