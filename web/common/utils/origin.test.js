import test from "node:test"
import assert from "node:assert"
import { media_origin, media_path, media_srcset, media_url } from "./origin.js"

/**
 * **The media origin, and the one decision the page makes with it.**
 *
 * The door's own deficiency is the reason this module exists: a body served
 * through the custom-scheme door arrives whole or not at all, and a range is
 * capped at 4 MiB with no `content-length` — so an `<audio>` cannot say how
 * long it is and cannot be scrubbed. The core's loopback origin is the fix,
 * and all the page does is spell a node path its way.
 *
 * These cells pin both halves: a node path is mapped while the origin is up,
 * and *nothing else ever is* — a `blob:` is bytes we already hold, a `data:`
 * URL is a picture in the string, and someone else's host is someone else's.
 * They also pin the two properties the call sites depend on: the origin is
 * read live (the bridge fills it in after the page boots), and a mapped URL
 * passing through a second time is left alone (`@stores/sound` puts the one
 * element's `src` through this after a tile already did).
 */

const LOOP = "http://127.0.0.1:51234/m/0123456789abcdef0123456789abcdef"

/** The bridge as the shell injects it: `media_origin` a string while the
 *  listener is up, `""` while it is not. */
const with_origin = (origin = LOOP) => {
	globalThis.__talebox__ = { media_origin: origin }
}

/** …and a plain browser, which has no bridge at all. */
const no_bridge = () => {
	delete globalThis.__talebox__
}

test("a browser has no media origin, and nothing is mapped", () => {
	no_bridge()
	assert.equal(media_origin(), "", "no bridge, no origin — and no throw asking")
	for (const path of [
		"/kurji/kurji/abc",
		"/kurji/blob/abc/thumb?max=125",
		"/tavla/charts/x.svg",
	])
		assert.equal(media_url(path), path, `${path} is already what a door serves`)
	assert.equal(media_url(""), "")
	assert.equal(media_url(undefined), undefined)
	assert.equal(media_url("blob:http://localhost:4000/9f2c"), "blob:http://localhost:4000/9f2c")
})

test("the origin goes in front of a node path, and nothing else", () => {
	with_origin()
	assert.equal(media_origin(), LOOP)
	// A node path, spelled the way every door in the product spells it
	assert.equal(media_url("/kurji/kurji/abc"), LOOP + "/kurji/kurji/abc")
	// …query and all: a rung is part of which bytes these are
	assert.equal(
		media_url("/kurji/kurji/abc?type=image/webp&max=500_2"),
		LOOP + "/kurji/kurji/abc?type=image/webp&max=500_2"
	)
	// The node's own services, not just kurji's
	assert.equal(media_url("/kurji/blob/abc/thumb?max=250"), LOOP + "/kurji/blob/abc/thumb?max=250")
	// The root is a path like any other
	assert.equal(media_url("/"), LOOP + "/")

	// Everything that is not a node path is left exactly as it stood
	for (const value of [
		"blob:http://localhost:4000/9f2c", // bytes we already hold
		"data:image/png;base64,iVBORw0KGgo=", // a picture in a string
		"https://media.talebox.dev/husak_vavon", // somebody else's host
		"http://tarak:4040/v1/audio/voices/afonso/audio", // the play room's stage
		"//elsewhere.example/kurji/kurji/abc", // protocol-relative: a host, not a path
		"kurji/kurji/abc", // relative: the page's own door, already right
		"", // nothing here
		undefined,
		null,
	])
		assert.equal(media_url(value), value, `${JSON.stringify(value)} is not ours to prefix`)

	// Idempotent: the store points the one element at a src a tile already
	// mapped, and the origin must not become a node path of its own
	const mapped = media_url("/kurji/kurji/abc")
	assert.equal(media_url(mapped), mapped)
	no_bridge()
})

test("the origin is read live, not baked at import", () => {
	// The page boots before the core's listener does: this module is imported
	// with no bridge, and the origin has to work anyway, later
	no_bridge()
	assert.equal(media_url("/kurji/kurji/abc"), "/kurji/kurji/abc")
	with_origin()
	assert.equal(media_url("/kurji/kurji/abc"), LOOP + "/kurji/kurji/abc")
	// A bridge that is not from this core (an older shell, a stub) maps nothing
	globalThis.__talebox__ = { media_origin: null }
	assert.equal(media_origin(), "")
	assert.equal(media_url("/kurji/kurji/abc"), "/kurji/kurji/abc")
	no_bridge()
})

test("an absolute URL of the family's box is a node path in a coat, and is mapped", async () => {
	// `share_origin()` is latched when the module loads, so the box has to be
	// known by then — a fresh instance is the honest way to say that
	globalThis.__talebox__ = {
		media_origin: LOOP,
		family: async () => ({ at: "https://box.example" }),
	}
	const fresh = await import("./origin.js?family")
	await new Promise((resolve) => setTimeout(resolve, 0))
	assert.equal(fresh.share_origin(), "https://box.example", "the box is the door here")
	assert.equal(
		fresh.media_url("https://box.example/kurji/kurji/abc?type=image/webp&max=1000_2"),
		LOOP + "/kurji/kurji/abc?type=image/webp&max=1000_2",
		"same bytes, real HTTP: the origin comes off and ours goes on"
	)
	// …while another host is still nobody's to claim
	assert.equal(
		fresh.media_url("https://elsewhere.example/kurji/kurji/abc"),
		"https://elsewhere.example/kurji/kurji/abc"
	)
	no_bridge()
})

test("the page's own origin is the door when no box is known — a browser, and an app before its family", async () => {
	with_origin()
	globalThis.location = { origin: "http://localhost:4000" }
	try {
		const fresh = await import("./origin.js?page")
		// No `family` on that bridge, so `share_origin()` is the page's own — the
		// browser's case of the same URL, and the app's before a box answers
		assert.equal(
			fresh.media_url("http://localhost:4000/kurji/kurji/abc"),
			LOOP + "/kurji/kurji/abc"
		)
		// A path there that is protocol-relative is a host, not a node path
		assert.equal(
			fresh.media_url("http://localhost:4000//elsewhere.example/x"),
			"http://localhost:4000//elsewhere.example/x"
		)
	} finally {
		delete globalThis.location
		no_bridge()
	}
})

test("a srcset maps every candidate, and leaves the descriptors alone", () => {
	with_origin()
	const ladder =
		"/kurji/kurji/abc?type=image/webp&max=125_2 125w, " +
		"/kurji/kurji/abc?type=image/webp&max=500_2 500w"
	assert.equal(
		media_srcset(ladder),
		`${LOOP}/kurji/kurji/abc?type=image/webp&max=125_2 125w, ` +
			`${LOOP}/kurji/kurji/abc?type=image/webp&max=500_2 500w`
	)
	// Density descriptors are the same rule (a face's three rungs)
	assert.equal(
		media_srcset("/kurji/kurji/p?max=125_2, /kurji/kurji/p?max=250_2 2x"),
		`${LOOP}/kurji/kurji/p?max=125_2, ${LOOP}/kurji/kurji/p?max=250_2 2x`
	)
	// A candidate that is not a node path keeps its own bytes
	assert.equal(
		media_srcset("blob:http://localhost:4000/1 2x, /kurji/kurji/abc?max=500_2 1x"),
		`blob:http://localhost:4000/1 2x, ${LOOP}/kurji/kurji/abc?max=500_2 1x`
	)
	// No `w` on one candidate is no descriptor, not a stray space
	assert.equal(media_srcset("/kurji/kurji/abc?max=500_2"), `${LOOP}/kurji/kurji/abc?max=500_2`)
	no_bridge()
})

test("empty in, empty out — a srcset is absent or it is a string", () => {
	with_origin()
	// `undefined` is how `Media.svelte` says "the upgrade has no ladder": it
	// must not become an empty attribute
	assert.equal(media_srcset(undefined), undefined)
	assert.equal(media_srcset(""), "")
	// …and with no origin the string is returned as it stands, byte for byte
	no_bridge()
	const ladder = "/kurji/kurji/abc?max=125_2 125w, /kurji/kurji/abc?max=500_2 500w"
	assert.equal(media_srcset(ladder), ladder)
	assert.equal(media_srcset(undefined), undefined)
})

test("a fetch that is not an element's comes home to the door's path", () => {
	// The inverse (`media_path`): a probe asks the *door* why an element's load
	// failed (`retry_after`, `thumb_probe`), and the door is addressed by path —
	// it is the shell's patched transport that answers, not the loopback socket.
	with_origin()
	assert.equal(media_path(`${LOOP}/kurji/blob/abc/thumb?max=125`), "/kurji/blob/abc/thumb?max=125")
	// A door path is already what a probe wants: untouched, and idempotent
	assert.equal(media_path("/kurji/kurji/abc"), "/kurji/kurji/abc")
	assert.equal(media_path(media_path(`${LOOP}/kurji/kurji/abc`)), "/kurji/kurji/abc")
	// Everything else is nothing to do with this module
	for (const value of ["blob:http://localhost:4000/1", "https://elsewhere/x", "", undefined])
		assert.equal(media_path(value), value, `${value} is not the loopback's`)
	// With no origin there is nothing to take off
	no_bridge()
	assert.equal(media_path(`${LOOP}/kurji/kurji/abc`), `${LOOP}/kurji/kurji/abc`)
})
