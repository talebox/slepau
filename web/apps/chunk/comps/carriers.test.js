/**
 * The three ratified noise rows, pinned by source (`docs/ui/plan.md` §The vocabulary):
 * the card's age moved to its edge (row 3), the empty well became a ghost
 * card (row 5), and the raw editor row became a real switch (row 12).
 *
 * `attic.test.js`'s idiom: read the `.svelte` as text, cut the template out
 * of the scripts and the stylesheet, and pin the carrier — the class, the
 * structure, the aria — so a later wave cannot quietly put the words back.
 * The last test compiles each touched component and holds it to the warning
 * set it had before this wave.
 */
import test from "node:test"
import assert from "node:assert"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

/** The file as text, relative to this test. */
const src_of = (f) => readFileSync(new URL(f, import.meta.url), "utf8")

/** The template only — the scripts (module and instance) and the stylesheet
 * out of the way (`attic.test.js`'s own cut). */
const markup_of = (s) => {
	const after_scripts = s.slice(s.lastIndexOf("</script>") + "</script>".length)
	return after_scripts.split("<style>")[0]
}

/** The stylesheet only. */
const style_of = (s) =>
	s.slice(s.indexOf("<style>") + "<style>".length).split("</style>")[0]

// ── row 3: the card's age is its edge, not a corner badge ───────────────

test("the card's age code is gone — the edge carries it now", () => {
	const src = src_of("./ChunkCard.svelte")
	const markup = markup_of(src)
	// The visible badge (`4 d`, `2.4 M`) and its small nowrap slot are gone
	assert.ok(!/class="tag icon" style="white-space: nowrap;"/.test(src))
	assert.ok(!/>\s*\{mstring\}\s*</.test(markup), "no bare age code in the template")
	// The card's edge is the carrier: the decay rides its own inline style
	assert.match(markup, /--fresh: \$\{freshness\(modified\)\}/)
	assert.match(markup, /border-radius: \$\{chunk\?\.children/, "the radius stays")
	assert.match(src, /import \{ freshness \} from "\.\/freshness"/)
})

test("the age stays reachable: a title, and a sentence a screen reader gets", () => {
	const src = src_of("./ChunkCard.svelte")
	const markup = markup_of(src)
	assert.match(
		markup,
		/title=\{mstring \? `modified \$\{mstring\} ago` : undefined\}/,
		"the tooltip says the same sentence the badge did"
	)
	assert.match(markup, /<span class="said">modified \{mstring\} ago<\/span>/)

	const css = style_of(src)
	// The standard visually-hidden clip recipe
	assert.match(css, /\.said \{[\s\S]*?position: absolute;[\s\S]*?width: 1px;[\s\S]*?height: 1px;[\s\S]*?overflow: hidden;[\s\S]*?clip-path: inset\(50%\);[\s\S]*?white-space: nowrap;/)
	// The timer that keeps the sentence current is untouched
	assert.match(src, /passed_since_pretty\(modified\)/)
	assert.match(src, /clear = setTimeout\(\(\) => update\(modified\), delay_ms\)/)
})

test("the edge's hairline fades with the same value the well sorts by", () => {
	const css = style_of(src_of("./ChunkCard.svelte"))
	// **The number is the sheet's own** (owner, 2026-10-06: *I modified it to
	// 40%, that seems better*): the fraction only says how loudly a fresh card
	// speaks, never whether freshness is the edge's value — that is
	// `freshness.js`'s, and the well sorts by it.
	assert.match(
		css,
		/\.chunk \{[\s\S]*?border: 1px solid[\s\S]*?color-mix\([\s\S]*?in srgb,[\s\S]*?var\(--selection\) calc\(var\(--fresh, 0\) \* 40%\),[\s\S]*?transparent[\s\S]*?\);/,
		"a 1px accent hairline, alpha = freshness"
	)
	// …and it does not fight the two existing state outlines
	assert.match(css, /\.chunk\.conflict \{[\s\S]*?outline: 2px dashed/)
	assert.match(css, /\.chunk\.staged \{[\s\S]*?outline: 2px dotted/)
})

// ── the corner: the people, no permission, inside the card ──────────────

test("the card draws no permission glyph and reads no level", () => {
	// The owner's ruling (2026-10-06): *lets remove the permission ugly eye
	// icon, no permission on the card.* The eye, the pencil and the key are
	// gone, the plate they sat in is gone, and the card no longer reads a level
	// at all — `chunk.access` has no reader left in this file.
	const src = src_of("./ChunkCard.svelte")
	const markup = markup_of(src)
	assert.ok(!/class="tag icon"/.test(src), "the permission plate is gone")
	assert.ok(!/chunk\??\.access/.test(src), "the card reads no level")
	assert.ok(!/viewBox="0 0 16 16"/.test(markup), "no hand-rolled permission svg")
	for (const [glyph, path] of [
		["eye", "M16 8s-3-5.5-8-5.5S0 8 0 8"],
		["pencil", "M12.146.146a.5.5 0 0 1 .708 0l3 3"],
		["key", "M0 8a4 4 0 0 1 7.465-2H14"],
	])
		assert.ok(!src.includes(path), `the ${glyph}'s path is gone`)
})

test("the card's corner is the house's face stack, inside the card", () => {
	const src = src_of("./ChunkCard.svelte")
	const markup = markup_of(src)
	assert.match(src, /import FaceStack from "@comps\/FaceStack\.svelte"/, "the shared stack")
	assert.match(
		markup,
		/\{#if faces\.length \|\| shared_public\}\s*<FaceStack \{faces\} public_access=\{shared_public\} \/>/,
		"the corner draws the owner's face and the public mark"
	)
	// The card's one face is the owner's, never a speaker-ordered room.
	assert.match(src, /owner_face\(chunk\?\.owner, user_claims\.user\)/)
	assert.ok(!/spoken_last|\.last\b/.test(markup), "a note is not a room: no speaker order")
	const css = style_of(src)
	// The 45px box that hung outside the card is gone …
	assert.ok(!/--size: 45px/.test(css), "no 45px plate")
	assert.ok(!/top: calc\(/.test(css), "nothing hangs above the card")
	assert.ok(!/\.photos\b/.test(css), "and no wrapping disc box")
	// … the stack stands a step in from the card's own bottom corner, with room
	// to breathe (the owner's ask, 2026-10-06: *they have no margin or spacing
	// to the corner, give it at least 8px bottom/right*). The shared block is
	// the one with `right:`; the top plate's own shared rule has neither side.
	const corner = [...css.matchAll(/\.bottom-tags \{([^}]*)\}/g)]
		.map((m) => m[1])
		.find((block) => block.includes("right:"))
	assert.ok(corner, "the corner has a rule of its own")
	const inset = (side) => {
		const m = corner.match(new RegExp(`${side}:\\s*([\\d.]+)(px|rem|em)?\\b`))
		assert.ok(m, `the corner keeps a ${side} inset`)
		return Number(m[1]) * (m[2] === "rem" || m[2] === "em" ? 16 : 1)
	}
	assert.ok(
		inset("right") >= 8,
		`at least 8px of the card on the right (got ${inset("right")}px)`
	)
	assert.ok(
		inset("bottom") >= 8,
		`and below (got ${inset("bottom")}px)`
	)
	// No plate of its own (the ruling above), so no inner corner left to round.
	assert.ok(
		!/border-top-left-radius/.test(corner),
		"a groundless corner has no radius to round"
	)
	// … on the card's own ground, not a plate of its own (the alarms keep theirs).
	assert.match(
		css,
		/\.top-tags \{\s*right: 0;\s*top: 0;\s*border-bottom-left-radius: 0\.7em;\s*background: var\(--background\);\s*\}/
	)
})

test("the corner is one face — no `most`, and the shares are not on the card", () => {
	const src = src_of("./ChunkCard.svelte")
	const markup = markup_of(src)
	// One face, so there is nothing to cap and nothing to count: `most` and its
	// `+n` are the stack's answer to a row that holds more than `most`
	// (`FaceStack.svelte`), and this corner holds the owner alone.
	assert.ok(!/most=/.test(markup), "no `most` — one face cannot overflow")
	assert.ok(!/\{rest\}/.test(markup), "and no count is drawn here")
	// The full set of people is not on the card: `faces.js`'s old list is gone,
	// and `props.access` is read once, for the public mark alone.
	assert.ok(!/share_users|photo_first/.test(src), "the shared-with list is gone")
	assert.equal(
		[...src.matchAll(/chunk\?\.props\?\.access/g)].length,
		1,
		"the card reads its shares once — the public mark alone"
	)
	// The one face is the owner's, its photo still the box's, so a real face
	// leads (`user_data.get_photos`).
	assert.match(src, /owner_face\(chunk\?\.owner, user_claims\.user\)/)
	assert.match(src, /user_data\.get_photos\(/)
	// And the public mark is still handed to the stack.
	assert.match(markup, /public_access=\{shared_public\}/)
})

test("the corner shows the public mark, never public as a person", () => {
	// A note shared publicly reads its level off the access list and hands the
	// stack the mark; a note that is not public hands it `""`, and no mark is
	// drawn. `public` never reaches the faces (below).
	const card = src_of("./ChunkCard.svelte")
	assert.match(card, /public_level\(chunk\?\.props\?\.access\)/)
	assert.match(card, /public_access=\{shared_public\}/)
	const faces = src_of("./faces.js")
	assert.match(
		faces,
		/return owner && owner !== me \? \[\{ user: owner \}\] : \[\]/,
		"the face rule names the owner and no other user — never `public`"
	)
	// And the shared stack draws that mark **in the row's own rhythm** (the
	// owner's ask, 2026-10-06: *don't separate the public icon from the faces,
	// it should be intertwined with them*) — one place in the overlap, not a
	// glyph parked behind a gap. `FaceStack` draws it for every placement.
	const stack = src_of("../../../common/comps/FaceStack.svelte")
	assert.match(stack, /class="mark"/, "the stack's own mark")
	assert.match(
		stack,
		/\.face,\s*\.mark \{[\s\S]*?margin-left: -0\.5rem/,
		"the mark is in the row's overlap, not outside it"
	)
	assert.ok(
		!/margin-right: 0\.35rem/.test(stack),
		"no gap parks it beside the faces"
	)
})

// ── row 5: an empty well is one ghost card ──────────────────────────────

test("the empty well says nothing in words — the ghost card is the door", () => {
	const src = src_of("../pages/Well.svelte")
	const markup = markup_of(src)
	for (const words of ["No chunks here", "Add one", "😲"])
		assert.ok(!src.includes(words), `"${words}" is gone from the file`)
	// A real button, in the cards' own grid, with an accessible name
	assert.match(
		markup,
		/class="grid-r"[\s\S]*?<button\s+class="ghost"\s+on:click=\{on_add\}\s+aria-label="Write the first note"\s*>/,
		"a ghost card inside the well's grid"
	)
	assert.match(markup, /<svg aria-hidden="true"/, "the plus is decoration")
	assert.match(
		markup,
		/d="M8 2a\.5\.5 0 0 1 \.5\.5v5h5/,
		"the plus glyph is the one the removed button drew"
	)
	// …and the door is still the same one
	assert.match(src, /const on_add = \(\) => \{\s*actions\.chunks\.new\(/)
	// The cards themselves are untouched
	assert.match(markup, /<Chunks chunks=\{nodes\.map\(\(v\) => v\[0\]\)\}/)
})

test("the ghost wears a card's body, dashed, in the cards' own grid", () => {
	const css = style_of(src_of("../pages/Well.svelte"))
	assert.match(
		css,
		/\.ghost \{[\s\S]*?min-height: 200px;[\s\S]*?max-height: 270px;[\s\S]*?width: 100%;[\s\S]*?display: grid;[\s\S]*?place-items: center;[\s\S]*?border: 2px dashed var\(--border\);[\s\S]*?border-radius: 2em;[\s\S]*?background: none;[\s\S]*?color: var\(--text-muted\);[\s\S]*?cursor: pointer;/,
		"Chunks.svelte's `.chunk` measurements, drawn dashed"
	)
	assert.match(css, /\.ghost:hover \{/)
	assert.match(css, /\.ghost svg \{\s*width: 2em;\s*height: 2em;/)
})

// ── row 12: the raw editor row is a real switch ─────────────────────────

test("the raw editor row is a switch, not an on/off word", () => {
	const src = src_of("./Drawer.svelte")
	const markup = markup_of(src)
	// The words are gone, the control that means them is real
	assert.ok(!/\? "on" : "off"/.test(src), "no on/off state text")
	assert.ok(!/class="state"/.test(src), "and no span for it")
	assert.ok(!/\.state \{/.test(src), "nor its CSS")
	// The row keeps its shape and its door
	assert.match(markup, /class="menu device"/)
	assert.match(markup, /title="The raw textarea — the whole note, block and all"/)
	assert.match(
		markup,
		/on:click=\{\(\) => \(\$local_settings\$\.raw_editor = !\$local_settings\$\.raw_editor\)\}/
	)
	// …and the setting is a switch, named by the button's own text
	assert.match(markup, /role="switch"/)
	assert.match(markup, /aria-checked=\{\$local_settings\$\.raw_editor\}/)
	assert.match(
		markup,
		/Raw editor\s*<span class="switch" aria-hidden="true"><span class="thumb" aria-hidden="true"><\/span><\/span>/
	)
})

test("the switch's thumb position and colour carry the setting", () => {
	const css = style_of(src_of("./Drawer.svelte"))
	assert.match(
		css,
		/\.switch \{[\s\S]*?margin-left: auto;[\s\S]*?width: 2\.2em;[\s\S]*?height: 1\.2em;[\s\S]*?border-radius: 99px;[\s\S]*?background: var\(--border\);[\s\S]*?position: relative;/
	)
	assert.match(
		css,
		/\.thumb \{[\s\S]*?position: absolute;[\s\S]*?top: 0\.15em;[\s\S]*?left: 0\.15em;[\s\S]*?width: 0\.9em;[\s\S]*?height: 0\.9em;[\s\S]*?border-radius: 50%;[\s\S]*?background: var\(--text-muted\);[\s\S]*?transition:[\s\S]*?transform 0\.15s ease,[\s\S]*?background 0\.15s ease;/
	)
	assert.match(css, /\[aria-checked="true"\] \.switch \{\s*background: var\(--selection\);/)
	assert.match(
		css,
		/\[aria-checked="true"\] \.thumb \{\s*transform: translateX\(1em\);\s*background: var\(--background\);/
	)
	// Motion is decoration here: reduce it, the position and colour stay
	assert.match(
		css,
		/@media \(prefers-reduced-motion: reduce\) \{[\s\S]*?\.switch,[\s\S]*?\.thumb \{\s*transition: none;/
	)
})

// ── the touched components still compile — and no new warning ───────────

/** Warning codes per file, as this wave found them: `Drawer`'s
 * commented-out `.experimental` selector and `Well`'s clicking halves are
 * pre-existing (the same codes the file emitted before the wave). Any new
 * code, or any new instance of one, fails — which is the point. */
const PREEXISTING = {
	"./ChunkCard.svelte": {},
	"./Drawer.svelte": { "css-unused-selector": 1 },
	"../pages/Well.svelte": {
		"a11y-click-events-have-key-events": 3,
		"a11y-no-static-element-interactions": 3,
	},
}

const codes_of = (warnings) =>
	warnings.reduce((all, w) => ((all[w.code] = (all[w.code] ?? 0) + 1), all), {})

test("the touched components compile without a new warning", () => {
	for (const [file, expected] of Object.entries(PREEXISTING)) {
		const { warnings } = compile(src_of(file), { generate: "dom", filename: file })
		const codes = codes_of(warnings)
		assert.deepEqual(
			codes,
			{ ...expected },
			`${file}: ${warnings.map((w) => `${w.code} (${w.message})`).join("; ")}`
		)
	}
})
