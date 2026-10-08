import test from "node:test"
import assert from "node:assert"
import { facts_of, builds_of } from "./facts.js"

const mb = (b) => `${(b / 2 ** 20).toFixed(0)} MB`

test("a video lists what a video has, in order", () => {
	const video = {
		meta: {
			type: "video/mp4",
			size: 15 * 2 ** 20,
			probe: {
				kind: "video",
				width: 1920,
				height: 1080,
				duration: 83,
				fps: 29.97,
				c_v: "h264",
				c_a: "aac",
				b_v: 800_000,
			},
		},
	}
	assert.deepEqual(facts_of(video, mb), [
		["kind", "video"],
		["size", "1920 × 1080"],
		["length", "1:23"],
		["fps", "29.97"],
		["video", "h264"],
		["audio", "aac"],
		["bitrate", "800k"],
		["file", "15 MB"],
		["mime", "video/mp4"],
	])
})

test("a document has pages and no pixel size; a raw has neither", () => {
	const pdf = { meta: { type: "application/pdf", size: 2 ** 20, probe: { kind: "document", pages: 12 } } }
	assert.deepEqual(facts_of(pdf, mb), [
		["kind", "document"],
		["pages", 12],
		["file", "1 MB"],
		["mime", "application/pdf"],
	])
	const raw = { meta: { type: "image/x-canon-cr2", size: 3 * 2 ** 20 } }
	assert.deepEqual(facts_of(raw, mb), [
		["kind", "raster"],
		["file", "3 MB"],
		["mime", "image/x-canon-cr2"],
	])
})

test("nothing is printed for what isn't there", () => {
	assert.deepEqual(facts_of(undefined), [])
	assert.deepEqual(facts_of({ meta: { type: "", size: 0 } }), [])
	// A whole fps stays whole; an audio track with no codec name is still there
	const clip = { meta: { probe: { fps: 24, has_audio: true, has_cover: true } } }
	assert.deepEqual(facts_of(clip), [
		["fps", "24"],
		["audio", "yes"],
		["cover", "yes"],
	])
})

test("the builds line sums the pile and flags a failure", () => {
	assert.deepEqual(builds_of(undefined), { list: [], hits: 0, failed: false })
	const b = builds_of({
		versions: {
			"max=500_2": { count: 7, time: 0.4, meta: { type: "image/webp", size: 10 } },
			"max=2000_2": { count: 2, error: "boom", meta: { type: "image/webp", size: 0 } },
		},
	})
	assert.equal(b.list.length, 2)
	assert.equal(b.list[0].key, "max=500_2")
	assert.equal(b.hits, 9)
	assert.equal(b.failed, true)
})
