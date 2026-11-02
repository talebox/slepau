/**
 * **A message's pictures are all walkable, even behind a `+N`** — one tap,
 * the whole album.
 *
 * The album is read off the DOM at the tap (`lib/open_pictures.js`), and a
 * band used to be read as the `<img>`s it *drew*: a collage of four, so a
 * message of ten pictures was a four-long walk and the `+N` was a dead end
 * (the owner's report, 2026-10-09: *I should be able to scroll through all of
 * them, even if they're hidden behind a +6*). So the band declares its own
 * album (`MediaBand.svelte`'s `.media[data-album]`) and the walk expands the
 * declaration **in place** — the hidden six stand between the band and
 * whatever the message draws after it, not appended at the end.
 *
 * This is the action's own test, so it hands it the only three DOM things it
 * reads — `querySelectorAll`, `addEventListener` and `closest` — as plain
 * objects (below): no jsdom, and the seams the other cells pin (a real
 * `<img>`, a chart's `data-record`, the one stage store) are held here as
 * behaviour rather than as source text.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { open_pictures } from "./lib/open_pictures.js"
import { close_stage, stage$, walk_stage } from "./lib/gallery.js"

// ── a hand-rolled DOM ───────────────────────────────────────────────
// The action reads a message through `querySelectorAll`, `addEventListener`
// and `closest`, so a node that answers those three is the whole of what it
// needs. Elements know their tag, attributes, children and parent; the
// selector matcher covers the simple selectors the action names (a tag, a
// class, an attribute, and comma lists of them).
const descendants = (node) => node.children.flatMap((c) => [c, ...descendants(c)])

const has_class = (node, name) => (node.attrs.class ?? "").split(/\s+/).includes(name)

function matches(node, part) {
	const tag = part.match(/^[a-z]+/)?.[0] ?? ""
	if (tag && node.tag !== tag) return false
	for (const m of part.slice(tag.length).matchAll(/\.([\w-]+)|\[([\w-]+)(?:=([^\]]*))?\]/g)) {
		if (m[1]) {
			if (!has_class(node, m[1])) return false
		} else if (node.getAttribute(m[2]) == null) {
			return false
		} else if (m[3] != null && node.getAttribute(m[2]) !== m[3].replace(/^["']|["']$/g, "")) {
			return false
		}
	}
	return true
}

const any = (node, sel) => sel.split(",").some((part) => matches(node, part.trim()))

function closest(node, sel) {
	for (let n = node; n; n = n.parent) if (any(n, sel)) return n
	return null
}

function el(tag, attrs = {}, children = []) {
	const node = {
		tag,
		attrs,
		children,
		parent: null,
		listeners: {},
		get dataset() {
			const out = {}
			for (const [k, v] of Object.entries(attrs))
				if (k.startsWith("data-"))
					out[k.slice(5).replace(/-([a-z])/g, (_, c) => c.toUpperCase())] = v
			return out
		},
		get src() {
			return attrs.src
		},
		getAttribute: (name) => (name in attrs ? attrs[name] : null),
		addEventListener(type, fn) {
			;(node.listeners[type] ??= []).push(fn)
		},
		removeEventListener(type, fn) {
			node.listeners[type] = (node.listeners[type] ?? []).filter((f) => f !== fn)
		},
		closest: (sel) => closest(node, sel),
		querySelector: (sel) => descendants(node).find((n) => any(n, sel)) ?? null,
		querySelectorAll: (sel) => descendants(node).filter((n) => any(n, sel)),
	}
	for (const child of children) child.parent = node
	return node
}

/** The tap: every click handler the action put on the message, with the
 *  target the hand landed on. Returns whether the stage claimed it. */
function tap(root, target) {
	let claimed = false
	for (const fn of root.listeners.click ?? [])
		fn({ target, preventDefault: () => (claimed = true) })
	return claimed
}

/** A picture of a record, drawn with a *version* of the bytes — the band's
 *  own `?type=image/webp&max=500_2` — so the walk has to read the record id
 *  back out of the src (`lib/media.js::record_id`). */
const picture = (id) => el("img", { src: `/kurji/${id}?type=image/webp&max=500_2` })

const ten = [
	"kohuf_sohul_gazam_rasat",
	"kohuf_sohul_gazam_rasap",
	"kohuf_sohul_gazam_rasak",
	"kohuf_sohul_gazam_rasam",
	"kohuf_sohul_gazam_rasan",
	"kohuf_sohul_gazam_rasal",
	"kohuf_sohul_gazam_rasab",
	"kohuf_sohul_gazam_rasad",
	"kohuf_sohul_gazam_rasaf",
	"kohuf_sohul_gazam_rasag",
]

// ── the walk is the message's pictures, not the tiles it drew ───────
test("a ten-picture band walks all ten, in order, though the collage drew four", () => {
	close_stage()
	const drawn = ten.slice(0, 4).map(picture)
	const media = el("div", { class: "media", "data-album": ten.join(" ") }, drawn)
	const root = el("article", {}, [media])

	open_pictures(root)
	assert.equal(tap(root, drawn[0]), true, "the tap is the stage's")

	assert.deepEqual(get(stage$), { list: ten, id: ten[0] }, "the album is all ten, in order")

	// A record the collage never drew is still on the walk: the `+6` is where
	// the hidden ones start, not where the album ends.
	walk_stage(ten[6])
	assert.equal(get(stage$).id, ten[6], "a hidden record is reachable by walking")
	assert.deepEqual(get(stage$).list, ten, "…and the walk is still the whole message")
})

test("the hidden six stand in place, before whatever the message draws after them", () => {
	close_stage()
	const drawn = ten.slice(0, 4).map(picture)
	const media = el("div", { class: "media", "data-album": ten.join(" ") }, drawn)
	const inline = picture("kohuf_sohul_gazam_rasaz")
	const root = el("article", {}, [media, inline])

	open_pictures(root)
	tap(root, inline)

	const { list } = get(stage$)
	assert.equal(list.length, 11, "ten in the band, one in her words")
	assert.deepEqual(list.slice(0, 10), ten, "the band's ten come first, in their own order")
	assert.equal(list[10], "kohuf_sohul_gazam_rasaz", "and her words' picture is drawn after them")
})

// ── one album, whatever the kinds ───────────────────────────────────
// A band declares **every** record it draws (the owner's report, 2026-11-03:
// *if I click on images the viewer comes up but doesn't let me scroll through
// the rest of the audio attachments*): its collage's pictures first — hidden
// ones included — and then its rows, the sounds and the cards. So a tap on a
// picture walks onto the sounds of the same message and back.
test("a picture and its message's sounds are one walk, in the order it reads", () => {
	close_stage()
	const pics = ["kohuf_sohul_gazam_rasat", "kohuf_sohul_gazam_rasap"]
	const sounds = ["kohuf_sohul_gazam_rasas", "kohuf_sohul_gazam_rasan"]
	const pdf = "kohuf_sohul_gazam_rasad"
	const declared = [...pics, ...sounds, pdf]
	// What the band draws: the collage's tiles, and the rows under them — a strip
	// per sound, a card for the pdf. Only the declaration is read; the rows are
	// DOM the walk must not count a second time.
	const media = el("div", { class: "media", "data-album": declared.join(" ") }, [
		...pics.map(picture),
		el("div", { class: "audio" }, [el("div", { class: "pill" })]),
		el("div", { class: "audio" }, [el("div", { class: "pill" })]),
		el("a", { class: "card" }, [el("svg", { class: "icon" })]),
	])
	const root = el("article", {}, [media])

	open_pictures(root)
	assert.equal(tap(root, media.children[0]), true, "the tap is the stage's")
	assert.deepEqual(get(stage$), { list: declared, id: pics[0] }, "one album of five")

	// ←/→ walks from a picture onto the first sound and on to the second, then
	// the card — the order the message reads, not the kinds' own order.
	walk_stage(sounds[0])
	assert.deepEqual(get(stage$), { list: declared, id: sounds[0] })
	walk_stage(sounds[1])
	walk_stage(pdf)
	assert.equal(get(stage$).id, pdf, "and on to the pdf")
	assert.deepEqual(get(stage$).list, declared, "the walk never shrinks to the row it stands on")

	// A sound's strip and a card are **not** this action's: pressing one falls to
	// the band's own doors (`MediaBand.svelte`), which open the same declaration.
	assert.equal(tap(root, media.children[2]), false, "a strip is nobody's picture")
	assert.equal(tap(root, media.children[4]), false, "nor is a card")
})

test("a mixed band stands whole, in place, before whatever the message draws after it", () => {
	close_stage()
	const pics = ["kohuf_sohul_gazam_rasat", "kohuf_sohul_gazam_rasap"]
	const sound = "kohuf_sohul_gazam_rasas"
	const media = el("div", { class: "media", "data-album": [...pics, sound].join(" ") }, [
		picture(pics[0]),
		picture(pics[1]),
		el("div", { class: "audio" }, [el("div", { class: "pill" })]),
	])
	const inline = picture("kohuf_sohul_gazam_rasaz")
	const root = el("article", {}, [media, inline])

	open_pictures(root)
	tap(root, inline)
	assert.deepEqual(get(stage$).list, [...pics, sound, "kohuf_sohul_gazam_rasaz"])
	assert.equal(get(stage$).id, "kohuf_sohul_gazam_rasaz", "her words' picture is last")
})

// ── the seams that must not move ────────────────────────────────────
test("a message with no band is its inline pictures, exactly as before", () => {
	close_stage()
	const a = picture("kohuf_sohul_gazam_rasat")
	const chart = el("svg", { "data-record": "kohuf_sohul_gazam_rasak" })
	const root = el("article", {}, [a, chart])

	open_pictures(root)
	assert.equal(tap(root, a), true)
	assert.deepEqual(get(stage$), {
		list: ["kohuf_sohul_gazam_rasat", "kohuf_sohul_gazam_rasak"],
		id: "kohuf_sohul_gazam_rasat",
	})

	// The chart is a record like a picture (`data-record`, `lib/inline_charts.js`):
	// a tap on it opens the same stage, at its own place in the walk.
	assert.equal(tap(root, chart), true)
	assert.equal(get(stage$).id, "kohuf_sohul_gazam_rasak")
})

test("a tap on the +N opens the first picture it hid, not the fourth it covers", () => {
	close_stage()
	const drawn = ten.slice(0, 3).map(picture)
	const last = el("button", { class: "tile" }, [
		picture(ten[3]),
		el("span", { class: "more", "data-record": ten[4] }),
	])
	const media = el("div", { class: "media", "data-album": ten.join(" ") }, [...drawn, last])
	const root = el("article", {}, [media])

	open_pictures(root)
	assert.equal(tap(root, last.children[1]), true, "the +N is an affordance of its own")

	assert.deepEqual(get(stage$), { list: ten, id: ten[4] }, "the walk opens where the collage stopped")
})
