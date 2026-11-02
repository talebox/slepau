/**
 * **One parse, one record** (`@utils/record`) — the rule two views compare on.
 *
 * The two spellings it replaces (`media_html.js`', `apps/tavla/lib/media.js`',
 * and `@stores/peaks`' `id_of`) each read their own route; a strip in a chat
 * and the same record's viewer held two of them, and the store's identity was
 * the URL, so one record was two items (`@stores/sound`'s `id`). What is pinned
 * here is the whole set of shapes the product emits, in one place.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { record_id } from "./record.js"

const ID = "ganud_navuv_nohok_fosug"

test("every spelling the product emits answers the same record", () => {
	// the formatter's twins (`slepau/chunk/src/format.rs`): the bare route, an
	// audio transcode, the video ask with its codecs and bitrates
	assert.equal(record_id(`/kurji/kurji/${ID}`), ID)
	assert.equal(record_id(`/kurji/kurji/${ID}?type=audio/mpeg`), ID)
	assert.equal(
		record_id(`/kurji/kurji/${ID}?type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k`),
		ID
	)
	// a picture's route and rung (`apps/tavla/lib/media.js`), and the original
	assert.equal(record_id(`/kurji/${ID}`), ID)
	assert.equal(record_id(`/kurji/${ID}?type=image/webp&max=1000_2`), ID)
	assert.equal(record_id(`/kurji/${ID}?raw=true`), ID)
	// absolute, as a link or an `<img>` from another origin
	assert.equal(record_id(`https://box.example/kurji/kurji/${ID}?audio`), ID)
	assert.equal(record_id(`https://box.example/kurji/${ID}`), ID)
	// the peaks door hangs off the same route (`@stores/peaks::peaks_url`)
	assert.equal(record_id(`/kurji/kurji/${ID}/peaks`), ID)
})

test("a body kurji does not serve names no record", () => {
	assert.equal(record_id("/tavla/charts/duck.svg"), null, "a chart from before charts were records")
	assert.equal(record_id("blob:https://box/1234"), null, "a file still uploading")
	assert.equal(record_id("/kurji/"), null, "a route with no id in it")
	assert.equal(record_id(""), null)
	assert.equal(record_id(undefined), null)
	assert.equal(record_id(null), null)
})

test("an id is decoded, because a URL is not a name", () => {
	assert.equal(record_id("/kurji/kurji/a%20b"), "a b")
})
