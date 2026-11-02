/**
 * **The three voices** — the message-voice palette, pinned (`index.scss`, the
 * owner's ruling, 2026-10-03):
 *
 *   - **mine is neutral, always** — no hue — and it has to read on the dark
 *     theme, where it used to sit 0.03 above a pane that was `--background-body`
 *     plus the 6% wash (it read as part of the background: the owner's report);
 *   - **anybody else's wears a slight tint of their own hue** — the hue their
 *     own disc draws (`hue_of`), mixed into the same plate;
 *   - **hers wears the same plate as theirs, in a room** — while her own 1:1
 *     keeps the document look it always had: full width, no cap, no plate.
 *
 * The cells are the seams, held as text because a colour has no browser to run
 * in here: the plate token lives in the island's sheet and *not* in the shell's
 * (that one is every island's, and no other island speaks), a speaker's hue
 * rides their own message element off the one hash module, her plate hangs on
 * the store's own fact (`store/room.js::in_room`), and one answer is one plate
 * however many parts it was said in.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const read = (name) => readFileSync(new URL(name, import.meta.url), "utf8")
const scss = read("./index.scss")
const water = read("../../common/optics/styles/water.css")
const app = read("./App.svelte")
const user = read("./UserMessage.svelte")
const assistant = read("./AssistantMessage.svelte")
const slot = read("./MsgSlot.svelte")

/**
 * **The bands wear the room too** (the owner's ask, 2026-10-02: *can this
 * background chat hue also affect the header/footer backgrounds*): both take
 * `--room-veil` — the house's veil ("the ground, in front of the ground",
 * `water.css`) **rebuilt at the room's hue** rather than stirred into the
 * island's, because a mix of two hues is a third one.
 *
 * **And the wall is grounded on the pane's own colour**: the pane paints its own
 * `--background-body` (the room's neutral). Without that it sat on the *page* —
 * the island's hue — so the ground was a blend while the bands were the room's,
 * which is the owner's second finding (2026-10-02: *the header/footer feel
 * different than the background hue on the milo chat*, a blue-violet room whose
 * wall read green).
 */
test("the header's band and the composer's wear the room's hue", () => {
	assert.match(
		scss,
		/--room-veil: oklch\(0\.99 calc\(var\(--c-bg\) \* 2\) var\(--neutral-h\) \/ 0\.72\)/,
		"the house veil, rebuilt at the room's hue — never two hues stirred together"
	)
	assert.match(
		scss,
		/--neutral-h: var\(--ground-h, var\(--h, 150\)\)/,
		"the pane's one hue: the room's, with the island's behind it"
	)
	assert.equal(
		(scss.match(/--background-body: oklch\([^\n]*var\(--neutral-h\)\)/g) ?? []).length,
		2,
		"and the pane's own neutrals ride it too — light and dark, nothing else"
	)
	assert.equal(
		(scss.match(/background: var\(--room-veil, var\(--veil, transparent\)\)/g) ?? []).length,
		2,
		"the header's band and the composer's — and nothing else"
	)
	// **The wall's own ground is the pane's, not the page's** — without it the pane
	// sat on water.css's `body` (the island's hue) while the bands were the room's,
	// which is why a blue-violet room's wall read green (the owner's second
	// finding, 2026-10-02). The block is the pane's own — the one `.chat-area`
	// stacking context, found by its `isolation`.
	const pane_at = scss.indexOf("isolation: isolate;")
	assert.ok(pane_at > -1, "the pane has its own stacking context")
	assert.match(
		scss.slice(pane_at, scss.indexOf("\n}", pane_at)),
		/background: var\(--background-body\);/,
		"grounded on the pane's own neutral, not the page's"
	)
})

/**
 * **A room's colour arrives at once** — the owner's ruling, 2026-10-03: *just
 * drop the transition completely … its not worth all the browser work*. The story
 * of the day is kept here because the next hand will want to try it again: the ask
 * was *make that background transition over a 1s period*, which repainted the
 * pane's **masked wall** sixty times a second (*now it's lagging on the browser bc
 * of repainting over that whole 1 sec*); the cure was a layer cross-faded by
 * `opacity` on the compositor (told so with `will-change`), which was *still REALLY
 * slow* down to 400ms on an ease-out; and the answer is that a whisper of tint is
 * not worth any of it. So the wash and the packed wall are painted **once**, when
 * the room changes — no `transition`, no layer to cross, no compositor hint.
 *
 * What is left is the palette, and it lives where it always wanted to: the pane's
 * own `::before` (the wash) and `::after` (the marks), one under the other in the
 * pane's own stacking context — not an element, so `App.svelte` has nothing in
 * these books at all.
 */
test("a room's colour arrives at once, and costs one paint", () => {
	assert.equal(
		(scss.match(/room-fade|will-change|contain: paint/g) ?? []).length,
		0,
		"the number, the layer and the compositor hint are gone"
	)
	assert.equal(
		(scss.match(/transition:[^;\n]*var\(--neutral-h\)[^;\n]*;/g) ?? []).length,
		0,
		"and nothing interpolates the room's colour any more"
	)
	assert.ok(
		!/fade|cubicOut|room_fade|room-hue/.test(app),
		"the app has nothing left to hand over — no `{#key}`, no `fade`, no curve"
	)

	// **The pane's own two pseudo-elements**, the wash under everything and the
	// packed wall over it: one shared box (`rule()` reads the first spelling of a
	// selector, and `&::after {` also opens the shared one, so the two are pinned by
	// their own bodies below).
	const paint = rule(scss, "&::before,\n\t&::after")
	assert.match(paint, /inset: 0;/, "the pane, whole")
	assert.match(paint, /z-index: -1;/, "over the pane's ground, under every word of it")
	assert.match(paint, /pointer-events: none;/, "and out of the hand's way")
	assert.match(
		paint,
		/background-color: oklch\(var\(--paint-l, 0\.55\) 0\.16 var\(--ground-h, var\(--h, 150\)\)\);/,
		"the room's own hue, with the house's behind it — never the reader's"
	)
	assert.match(
		scss,
		/&::before \{\n\t\topacity: 0\.06;\n\t\}/,
		"the wash, at the alpha a *field* needs"
	)
	assert.match(
		scss,
		/&::after \{\n\t\topacity: 0\.07;[\s\S]*?\n\t\tmask-image: url\("\.\/wallpaper\.svg"\);/,
		"and the packed wall over it, as a mask"
	)
})

/** One SCSS rule by selector, brace-balanced, so a pin cannot be met by a
 *  neighbour's line (`acts.test.js`'s own reader — this sheet is nested, so the
 *  selectors here are the nested spellings: `&.user`, `&.assistant.participant`). */
function rule(text, selector) {
	// A selector may head a list (`svg.chart, img.chart`), so a match is found by
	// its own `{` rather than by the literal `selector {`.
	const solo = text.indexOf(`${selector} {`)
	const at = solo > -1 ? solo : text.indexOf(`${selector},`)
	assert.ok(at > -1, `${selector} has a rule`)
	const from = solo > -1 ? solo + selector.length + 1 : text.indexOf("{", at) // the selector's own `{`
	let depth = 0
	for (let i = from; i < text.length; i++) {
		if (text[i] === "{") depth++
		else if (text[i] === "}") {
			depth--
			if (depth === 0) return text.slice(from + 1, i)
		}
	}
	assert.fail(`${selector}'s rule closes`)
}

/** A `.svelte` file's own `<style>` block — where its component-scoped rules are. */
function style_of(text) {
	const at = text.indexOf("<style>")
	assert.ok(at > -1, "the component carries its own stylesheet")
	return text.slice(at + "<style>".length, text.lastIndexOf("</style>"))
}

// ── the plate (the island's own token) ─────────────────────────────────

test("the plate is the island's own token, with a value for each theme", () => {
	const island = rule(scss, "main.tavla")
	// Light: the lightness the light plate already read fine at (0.9), the chroma
	// a hair so it is the island's grey and not a slab of blue. Dark: 0.4 — the
	// ~0.10 gap against the ~0.30 pane that `--button-base` (0.33) did not have.
	assert.match(
		island,
		/--speech: oklch\(0\.9 0\.02 var\(--neutral-h\)\)/,
		"light: 0.9, a hair of chroma — of the room's hue"
	)
	assert.match(
		rule(island, "@media (prefers-color-scheme: dark)"),
		/--speech: oklch\(0\.4 0\.02 var\(--neutral-h\)\)/,
		"dark: 0.4, the gap the owner's screenshot asked for"
	)
	// **Not in `water.css`**: that sheet dresses every island, and this token is a
	// message plate's (the sheet says so where it is declared).
	assert.ok(!/--speech/.test(water), "the shell's base sheet keeps no copy")
})

test("mine is neutral; anybody else's is the same plate with their hue in it", () => {
	const msg = rule(scss, ".msg")
	const user_block = rule(msg, "&.user")
	// Mine: the neutral plate, and no tint of mine anywhere.
	assert.match(user_block, /\n\t\t\tbackground: var\(--speech\);\n/, "my bubble is the plate")
	// Theirs: the plate with the speaker's own hue mixed in — the disc's own
	// profile (`--paint-l`, `--mark-h`) at a 16th, into either theme's plate.
	assert.match(
		rule(rule(user_block, "&.other"), ".bubble"),
		/background: var\(--voice\)/,
		"their bubble is the mix"
	)
	const voice = rule(msg, "&.user.other,\n\t&.assistant.participant")
	assert.match(voice, /--voice: color-mix\(\n\t\t\tin srgb,/, "one spelling of the tint")
	assert.match(
		voice,
		/oklch\(var\(--paint-l, 0\.55\) 0\.16 var\(--mark-h, 150\)\) 16%,\n\t\t\tvar\(--speech\)/,
		"the disc's hue and chroma, a 16th of it, into the plate"
	)
	// **One spelling, not two**: the tint is declared once, for the two voices
	// that wear a hue, and neither is mine.
	assert.equal((scss.match(/--voice:/g) ?? []).length, 1, "one declaration of the tint")
})

// ── whose hue it is (the disc's own hash) ──────────────────────────────

test("a speaker's own hue rides their message, off the one hash", () => {
	// The property is spelled on the **message element** — the article — so
	// `--voice` resolves per speaker, and it is the speaker's own hue off the one
	// module (`identity.js`), never a second copy: a person draws from the wide
	// wheel (`hue_of`), and **hers comes out of her own band**
	// (`identity.js::box_hue_of`, 240–300), the same hue her thread's pane wears.
	for (const [name, text, from, hue] of [
		["UserMessage.svelte", user, "msg.author", "hue_of"],
		["AssistantMessage.svelte", assistant, "$assistant_name", "box_hue_of"],
	]) {
		assert.match(
			text,
			new RegExp(`import \\{ ${hue} \\} from "@utils\\/identity"`),
			`${name} reads the one hash`
		)
		assert.match(
			text,
			new RegExp(`--mark-h:\\$\\{${hue}\\(${from.replace(/[$]/g, "\\$")}\\)\\}`),
			`${name} hands the speaker's own hue to the plate`
		)
		assert.ok(
			!/from "@comps\/UserImg\.svelte"/.test(text),
			`${name} no longer reads the hash out of a component`
		)
	}
	// …and the pane is the room's own (`lib/rooms.js::pane_hue`), which is this
	// same module's two spellings chosen between — hers or the wide wheel's.
	assert.match(app, /import \{ [^}]*\bpane_hue\b[^}]*\} from "\.\/lib\/rooms\.js"/, "the pane asks the room")
})

// ── her plate, and the store fact it hangs on ──────────────────────────

test("her answer is a voice in a room, and a document in her own chat", () => {
	const msg = rule(scss, ".msg")
	// **The document look is untouched** where she is alone with you: no plate,
	// no cap, no padding — the column the whole transcript is shaped for — and the
	// wrapper she is drawn in puts back the article's own row rhythm, so the answer
	// stands where it stood before a plate could ever wrap it.
	assert.match(
		rule(msg, "&.assistant .bubble"),
		/background: none;\n\t\tpadding: 0;\n\t\tmax-width: 100%;/,
		"her own chat: the document, full width"
	)
	assert.match(rule(msg, "&.assistant .plate"), /gap: 0\.35rem;/, "and the column's own rhythm")
	// **The plate** where people are: the shape a person's bubble wears (75% cap,
	// 0.5rem, the plate's padding), tinted with her own hue. **Not a second
	// `.bubble`**: her markdown blocks are the bubbles, and the one wrapper is the
	// plate — `.msg .bubble` must keep meaning *the message's own words*.
	const plate = rule(msg, "&.assistant.participant .plate")
	assert.match(plate, /background: var\(--voice\)/, "her hue, not the reader's")
	assert.match(plate, /max-width: 75%/, "the same cap as anybody's")
	assert.match(plate, /border-radius: 0\.5rem/, "the same radius")
	assert.match(plate, /padding: 0\.45rem 0\.8rem/, "the same padding")
	assert.match(plate, /align-self: flex-start/, "standing where a left-hand plate stands")
	assert.match(plate, /display: flow-root/, "and holding what a person's plate holds")
	assert.match(plate, /@media \(max-width: 40rem\) \{\n\t\t\tmax-width: 90%;/, "the phone's cap too")
	// **The class is the store's own fact** (`store/room.js::in_room`: members >
	// 1), so her 1:1 carries none and nothing above applies there.
	assert.match(assistant, /class:participant=\{\$in_room\}/, "a room with people in it")
	assert.match(assistant, /import \{[^}]*\bin_room\b[^}]*\} from "\.\/store\.js"/, "…read from the store")
})

test("one answer is one plate, however many parts it was said in", () => {
	// A turn that says something, calls a tool and then answers is *one* message:
	// its parts are wrapped, so the plate is one — two plates would read as two.
	const at = assistant.indexOf("{#if words.length}")
	assert.ok(at > -1, "her words are drawn under one gate")
	const wrapped = assistant.slice(at, assistant.indexOf("{/if}", at))
	assert.match(wrapped, /<div class="plate">/, "the one plate")
	assert.match(
		wrapped,
		/<div class="bubble md" use:inline_charts=\{charts\} use:inline_sizes use:copy_code use:media_html=\{Player\}>/,
		"the parts keep their own injections, exactly as they were"
	)
	assert.match(wrapped, /\{#each words as part\}/, "…one per part, inside the plate")
	// …and the plate is not a `.bubble`, so nothing that reads a message's own
	// words (`.msg .bubble`) counts her answer twice.
	assert.ok(
		!/<div class="bubble"[^>]*>\s*\{#each/.test(wrapped),
		"the wrapper is the plate, not a second bubble"
	)
})

// ── the who-row, and the pane ──────────────────────────────────────────

/**
 * **A part with no words draws nothing** (the owner's report, 2026-10-04: an
 * empty olive plate under her name, the spinner above it, while she called a
 * tool). A box writes `"\n\n"` between a thought and a call, and the `.bubble`
 * for such a part has padding and no line in it — the gate is `words.length`,
 * so a part that is one blank character is enough to draw it.
 *
 * It is the send end's own rule, said at the other end (`attach.test.js`:
 * *whitespace is not words*), and the view says it too (`view::has_words`,
 * `turns.rs::push_text`): here because the gate must hold per **frame** as well
 * as per part — the letter reveal sweeps a prefix, so a part that begins with
 * `"\n\n"` shows it alone for a few frames however many words follow.
 */
test("a part with no words draws no plate", () => {
	assert.match(
		assistant,
		/\$: words = shown_parts\.filter\(\(p\) => p\.kind === "text" && p\.text\.trim\(\)\)/,
		"the gate is words, not characters — and not the renderer's business"
	)
})

test("the who-row is as loud as the clock beside it", () => {
	// The owner's eye, 2026-10-03: on white, a name and a face at 0.55 read
	// thinner than the numeral a hair away. One row, one quiet — the clock's 0.7.
	const style = style_of(slot)
	assert.match(rule(style, ".who"), /opacity: 0\.7;/, "the name's own opacity")
	assert.match(rule(style, ".at"), /opacity: 0\.7;/, "…and the clock's, unchanged")
})

test("the pane is painted by the room, off the row's own flag", () => {
	// `lib/rooms.js::pane_hue` is the rule (its four cases, and which of them draw
	// from her band, are pinned in `rooms.test.js`); this is its wiring: the
	// **named** flag off the sidebar row
	// (`view.rs::Summary.named`, the pattern `Header.svelte` reads `last.author`
	// off), never the box's derived first line — and nothing painted at all where
	// there is no name to be had.
	assert.match(
		app,
		/\$: named_chat = \$conversations\.find\(\(c\) => c\.id === \$current_id\)\?\.named \?\? false/
	)
	assert.match(
		app,
		/\$: ground_h = pane_hue\(\$current_title, named_chat, \$room\.others, \$assistant_name\)/,
		"the room's name as a word — `$current_title`, never the store object"
	)
	// **A store read without its `$` is `"[object Object]"`**: every chat that had
	// a name would hash to the same hue (the owner's report, 2026-10-02: *every
	// chat … has exactly the same blue+pink hue background*) — pairs excepted,
	// because they answer with the person before any title is read.
	assert.ok(
		!/pane_hue\(current_title/.test(app),
		"the store itself is never handed in"
	)
	assert.match(
		app,
		/\$: ground = ground_h === null \? null : `--ground-h:\$\{ground_h\}`/,
		"a name's hue — and nothing at all where there is no name, so the sheet's own `--h` stands"
	)
	assert.equal(
		(app.match(/style=\{ground\}/g) ?? []).length,
		1,
		"worn once: by the pane, whose own wash and wall read it"
	)
	assert.ok(!/--ground-h:\$\{hue_of\(\$me\$\)\}/.test(app), "never the reader's own hue")
})

/**
 * **The blocks she draws are the room's furniture too** (the owner's ask,
 * 2026-10-04: *could we also style Lyra's codeblocks/charts etc.. so they don't
 * jump out and look strange*). `water.css` gives a fence its ground from
 * `--background` and its ink from `--code`, both on the **island's** `--h` — so a
 * fence in a room of another hue was a card off the island's page and not this
 * room's, which is what the eye caught: measured in sRGB, a red-brown wall
 * (`#3d2725`) with a teal-black slab (`#0e2020`) and cyan type (`#00e2e5`) on it,
 * where the room's own hue puts the slab at `#271917` and the ink at `#ff817a`.
 *
 * Inside the pane the pair is the room's, the same move the two neutrals above
 * make — the house's own lightnesses at `--neutral-h`, the ink at the accent
 * chroma of the room's hue — and it is **one pair**, because a fence, an inline
 * chip, a `mermaid` block and the ledger's raw call all read these two tokens.
 * The chart's plate reads the same `--background`, since the ask named charts.
 */
test("the blocks she draws ride the room's hue too", () => {
	assert.equal(
		(scss.match(/--background: oklch\([^\n]*var\(--neutral-h\)\)/g) ?? []).length,
		2,
		"the code ground: the room's own neutral, light and dark"
	)
	assert.equal(
		(scss.match(/--code: oklch\([^\n]*var\(--neutral-h\)\)/g) ?? []).length,
		2,
		"and the ink — the accent chroma at the room's hue, both themes"
	)
	assert.ok(
		!/--background: oklch\([^\n]*var\(--h\)\)/.test(scss),
		"never the island's hue: that is the card that jumped out of the room"
	)
	assert.match(
		rule(scss, "svg.chart"),
		/background: var\(--background\);\n\s*border-radius: 0\.4rem;/,
		"a chart stands on the same ground a fence does — not on the wallpaper"
	)
})
