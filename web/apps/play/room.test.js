/**
 * **The room's sections are paths** — the rule behind "a reload doesn't take me
 * off the section": one section per name, one name per path, and a path that
 * names none is the first page. `Audio.svelte` reads its route param through
 * `section_of` and writes a section through `section_path`; the pixels lane
 * walks the reload itself.
 */

import { test } from "node:test"
import assert from "node:assert/strict"

import { AUDIO_ROOM, PLAY_BASE, ROOM_VOICE, SECTIONS, section_of, section_path } from "./room.js"

test("the three sections, in the switch's own order", () => {
	assert.deepEqual(SECTIONS, ["speech", "music", "pipeline"])
	assert.equal(AUDIO_ROOM, `${PLAY_BASE}/audio`)
})

test("a path names its section", () => {
	assert.equal(section_of(`${AUDIO_ROOM}/speech`), "speech")
	assert.equal(section_of(`${AUDIO_ROOM}/music`), "music")
	assert.equal(section_of(`${AUDIO_ROOM}/pipeline`), "pipeline")
})

test("a path that names none is the first page", () => {
	for (const p of [AUDIO_ROOM, `${AUDIO_ROOM}/`, PLAY_BASE, "/", "", undefined, null])
		assert.equal(section_of(p), "speech", `${JSON.stringify(p)} is Speech`)
	assert.equal(section_of(`${AUDIO_ROOM}/nonsense`), "speech", "a stranger is no section")
	assert.equal(section_of(`${AUDIO_ROOM}/speech/`), "speech", "a trailing slash is no part of the name")
})

test("a query and a fragment are no part of the name", () => {
	assert.equal(section_of(`${AUDIO_ROOM}/music?q=1#x`), "music")
	assert.equal(section_of(`${AUDIO_ROOM}?q=1`), "speech")
})

test("every section has a path, and a stranger gets the first page's", () => {
	for (const s of SECTIONS) assert.equal(section_path(s), `${AUDIO_ROOM}/${s}`)
	assert.equal(section_path("nonsense"), `${AUDIO_ROOM}/speech`)
	assert.equal(section_path(undefined), `${AUDIO_ROOM}/speech`)
	// …and the round trip holds: the path a section writes names that section.
	for (const s of SECTIONS) assert.equal(section_of(section_path(s)), s)
})

test("the room starts on the owner's voice, in one place", () => {
	assert.equal(ROOM_VOICE, "hallie")
})
