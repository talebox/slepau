/**
 * The effort control (`Effort.svelte`; `docs/ui/plan.md` §The vocabulary row
 * 7): the level as shape, its word said once — and **where it stands** (the
 * owner's ruling, 2026-09-28: *move the header's reasoning effort on
 * people/group chat conversations where lyra participates into the settings*:
 * the box's own threads keep it in the header, a room with people she is in
 * wears it on its settings screen, a room she is not in wears it nowhere).
 *
 * The control used to be a `<select>` whose every option read `Thinking: …`
 * — the same two words three times over, and the thing being chosen (how much
 * thinking the turn gets) never drawn. Then it was a meter standing open in
 * the header: three boxes, three rungs, two-thirds of an inch of chrome for a
 * setting nobody watches. It is now what a setting like this should be — one
 * small mark (three rungs, the ones the level in force climbs filled) with the
 * ladder's three words behind it in a menu, the rung in force ticked. This
 * file holds the ladder's own rules (`lib/effort.js`), the control's markup and
 * size, and the two gates that place it: a mark that lost its button would
 * still look like a mark, and a control that grew back into a dashboard would
 * still pass every other test.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"
import { DEFAULT_EFFORT, EFFORT_LEVELS, EFFORT_WORD, effort_bars, effort_fields, effort_said } from "./lib/effort.js"

const src = readFileSync(new URL("./Effort.svelte", import.meta.url), "utf8")
const head = readFileSync(new URL("./Header.svelte", import.meta.url), "utf8")
const settings = readFileSync(new URL("./ChatSettings.svelte", import.meta.url), "utf8")

/** The template only — the scripts and the stylesheet out of the way. */
const markup = src
	.slice(src.lastIndexOf("</script>") + "</script>".length)
	.split("<style>")[0]

/** The control's own markup: its wrapper to the end of the template (it is all
 *  of the component's markup — one control, one file). */
const control = (() => {
	const at = markup.indexOf('class="effort-menu"')
	assert.ok(at > -1, "the control's own markup is in the component")
	return markup.slice(at)
})()

/** The component's own stylesheet (the button, its menu and a finger's metal). */
const style = src.slice(src.indexOf("<style>") + "<style>".length, src.lastIndexOf("</style>"))

const scss = readFileSync(new URL("./index.scss", import.meta.url), "utf8")

test("the ladder climbs: a higher rung lights more of the mark", () => {
	assert.deepEqual(EFFORT_LEVELS, ["off", "high", "max"], "low to high")
	assert.equal(effort_bars("off"), 0, "off is the floor — an empty mark is the picture")
	assert.equal(
		effort_bars("max"),
		EFFORT_LEVELS.length,
		"max fills the mark it is drawn with, bar for rung"
	)
	const [off, high, max] = EFFORT_LEVELS.map(effort_bars)
	assert.ok(high > off && max > high, "more effort, more metal")
	assert.equal(
		effort_bars("medium"),
		0,
		"a rung this header does not draw lights nothing (the box also knows low/medium/x1)"
	)
})

test("every rung is still nameable for a screen reader", () => {
	for (const level of EFFORT_LEVELS) {
		assert.match(effort_said(level), /^Thinking: /, "the control is named with the rung")
		assert.ok(effort_said(level).endsWith(EFFORT_WORD[level]), "and the rung has its word")
	}
	assert.equal(effort_said("high"), "Thinking: High")
	assert.equal(
		new Set(EFFORT_LEVELS.map(effort_said)).size,
		EFFORT_LEVELS.length,
		"each rung is its own name"
	)
	assert.equal(
		effort_said("medium"),
		"Thinking: medium",
		"a rung this header does not draw is still said, not `undefined`"
	)
})

test("the ladder's own words say what a first POST asks for", () => {
	assert.ok(EFFORT_LEVELS.includes(DEFAULT_EFFORT), "the default is one of the ladder's rungs")
	assert.equal(DEFAULT_EFFORT, "high")
	assert.deepEqual(effort_fields("off"), { enable_thinking: false }, "the floor thinks not at all")
	assert.deepEqual(effort_fields("high"), { enable_thinking: true, reasoning_effort: "high" })
	assert.deepEqual(effort_fields("max"), { enable_thinking: true, reasoning_effort: "max" })
	// A rung this header does not draw still names itself in the request.
	assert.deepEqual(effort_fields("medium"), {
		enable_thinking: true,
		reasoning_effort: "medium",
	})
})

test("the control is one button, and the ladder's words are behind it", () => {
	assert.ok(control.length, "the control is in the component")
	assert.ok(!/<select/.test(markup), "the select is gone")
	assert.ok(!/Thinking: Off/.test(markup), "no option repeats the words")
	assert.equal((control.match(/Thinking/g) ?? []).length, 0, "nothing on the face says it")
	assert.ok(!/role="radiogroup"/.test(control), "the row of rungs standing open is gone")
	assert.ok(!/class="rung/.test(markup), "…and so is a rung of it")

	// The mark that is the button: the level in shape, the level's name for
	// whoever listens, and a real button around both.
	assert.match(control, /class="ghost icon effort-btn"/, "the house's own icon button")
	assert.match(control, /aria-label=\{effort_said\(\$thinking\)\}/, "named with the level")
	assert.match(control, /title=\{`\$\{effort_said\(\$thinking\)\}/, "the tooltip says the level")
	assert.match(control, /aria-haspopup="menu"/, "and it opens a menu")
	assert.match(control, /aria-expanded=\{effort_open\}/, "which is a thing that opens")
	assert.match(control, /disabled=\{\$busy\}/, "a running turn keeps the control still")
	assert.match(
		control,
		/on:click=\{toggle\}/,
		"one click opens it (and places it first: the menu is fixed to the pane)"
	)
	assert.equal(
		(control.match(/class:on=\{effort_bars\(\$thinking\) > n\}/g) ?? []).length,
		1,
		"the button's fill is the level in force, bar for rung"
	)
	assert.match(
		control,
		/class="effort-word" aria-hidden="true"/,
		"the word under the thumb is painted, not read — the name says it once"
	)

	// The menu: one row per rung, the rung in force ticked and checked.
	assert.match(
		control,
		/<div class="menu" role="menu" style="left: \{menu_at\.x\}px; top: \{menu_at\.y\}px">/,
		"the menu is fixed to the pane, placed from the button's rect — never absolute inside a scroller"
	)
	assert.match(control, /\{#each EFFORT_LEVELS as level, n\}/)
	assert.equal((control.match(/role="menuitemradio"/g) ?? []).length, 1, "a row per rung")
	assert.match(control, /aria-checked=\{\$thinking === level\}/, "each row knows if it is the one")
	assert.match(control, /on:click=\{\(\) => pick_effort\(level\)\}/, "and picking one picks it")
	assert.match(control, /\{EFFORT_WORD\[level\]\}/, "each row is its own word")
	assert.match(
		control,
		/\{#if \$thinking === level\}<span class="tick" aria-hidden="true">✓<\/span>\{\/if\}/,
		"the one in force is ticked, like the menu's other items"
	)
	assert.equal(
		(control.match(/class:on=\{effort_bars\(level\) > n\}/g) ?? []).length,
		1,
		"each row draws its own rung"
	)
})

test("the mark is small, and steps up: the setting is a reminder, not a dashboard", () => {
	const heights = [...scss.matchAll(/i:nth-child\((\d)\) \{\n\t+height: ([\d.]+)rem;/g)].map(
		([, nth, rem]) => [Number(nth), Number(rem)]
	)
	assert.deepEqual(
		heights.map(([nth]) => nth),
		[1, 2, 3],
		"one height per bar of the mark, low to high"
	)
	for (let i = 1; i < heights.length; i++)
		assert.ok(heights[i][1] > heights[i - 1][1], `taller the higher: ${heights[i]}`)
	assert.ok(
		heights.at(-1)[1] <= 1,
		`the mark stands inside a line of the header (${heights.at(-1)[1]}rem)`
	)
	assert.match(scss, /i \{\n\t+width: 0\.18rem;/, "the bars are hairlines, not rungs to hit")
	assert.match(
		scss,
		/&\.on \{\n\t+opacity: 1;/,
		"the bars the level climbs are at full strength, the rest barely there"
	)
	assert.ok(!/min-width: 2\.2rem/.test(scss), "the grown-up boxes it used to wear are gone")
	assert.match(
		style,
		/@media \(pointer: coarse\) \{\n\t+button\.effort-btn \{\n\t+padding: 0\.5rem 0\.6rem;/,
		"a finger gets more metal: the same mark, a target you can hit"
	)
	// **The button's own box, wherever it stands** (the owner's ask retired every
	// button's border; the component is not the header, so it carries the look).
	assert.match(
		style,
		/button\.effort-btn \{[\s\S]*?border: 1px solid transparent;/,
		"the box is the size, never a line"
	)
	assert.match(style, /button\.effort-btn:hover:not\(:disabled\) \{\n\t\topacity: 1;/, "quiet until asked")
	assert.match(
		style,
		/button\.effort-btn\.changed \{\n\t\tcolor: #d0a34c;/,
		"a changed level still says so in ink"
	)
})

test("the level's word yields first when the header is a phone's", () => {
	// A 390px header gave the title 88px ("mornin…"). What could go: the title,
	// which is what a person actually reads — the faces beside it are marks and
	// the level's *mark* is the level's first carrier — or the level's *word*,
	// its third (the mark draws it, the button's own name says it, the menu's
	// rows spell it). The word goes first, at the app's one narrow breakpoint;
	// **the names that once crowded this line are gone outright** (the owner's
	// ruling, 2026-09-28: *faces YES, usernames no on that header*), so the
	// faces are never the thing hidden.
	assert.match(
		scss,
		/@media \(max-width: 40rem\) \{\n\t\t\.effort-word \{\n\t\t\tdisplay: none;\n\t\t\}\n\t\}/,
		"the word yields, the mark stays"
	)
	assert.ok(!/\.chips/.test(scss), "and the faces are never hidden by a width rule")
})

test("the control's own files still compile, mark and all", () => {
	for (const [name, text] of [
		["Effort.svelte", src],
		["Header.svelte", head],
		["ChatSettings.svelte", settings],
	]) {
		const { warnings } = compile(text, { generate: "dom", filename: name })
		assert.deepEqual(
			warnings.map((w) => `${w.code}: ${w.message}`),
			[],
			name
		)
	}
})

// ── Where the control stands ───────────────────────────────────────────

test("the dial is where the room is: her threads in the header, a people room in its settings", () => {
	// The owner's ruling, 2026-09-28: *move the header's reasoning effort on
	// people/group chat conversations where lyra participates into the settings.*
	// Two gates, twins of one rule (`lib/rooms.js::box_thread`): the header draws
	// it for the box's own threads, the settings screen for every other room with
	// people she is in — and a room she is not in has no thinking to set, so
	// neither draws it (`docs/tavla.md` §0). One control, two hosts.
	assert.match(
		head,
		/\{#if box_thread\(\$room\.members, \$room\.assistant, \$me\$\)\}\n\t\t\t<Effort bind:this=\{effort\} \/>/,
		"the header's gate is the box's own thread"
	)
	assert.ok(
		!/\$room\.assistant\}\}>\n\t\t\t<Effort/.test(head),
		"…and not the old `$room.assistant` gate: a people room's header carries no dial"
	)
	assert.match(
		settings,
		/\$: thinking_here = kept && !box_thread\(\$room\.members, \$room\.assistant, \$me\$\)/,
		"the settings screen's gate is the other half of the same rule"
	)
	// **And it reads the tick on screen** (the owner's ask, 2026-09-28: *effort
	// should show up dynamically when lyra answers is checked*): `kept` is the
	// checkmark's own state — the word the save will carry — so a room that
	// answers nothing asks nothing about thinking, without a round trip. The
	// checkmark stands a line above it, and both stand at the body's foot.
	assert.match(
		settings,
		/<span class="words">\{\$assistant_name\} answers<\/span>[\s\S]{0,80}<\/button>\n\t\t\{\/if\}\n\n\t\t\{#if thinking_here\}/,
		"her checkmark, then the effort it decides"
	)
	assert.ok(
		settings.indexOf("<Members") < settings.indexOf('class="answers"') &&
			settings.indexOf('class="answers"') < settings.indexOf("{#if thinking_here}"),
		"both at the bottom of the body"
	)
	assert.match(
		settings,
		/<div class="field">\n\t\t\t\t<span class="field-word">Thinking<\/span>\n\t\t\t\t<Effort bind:this=\{effort\} \/>/,
		"and it stands as a named row among the room's own settings"
	)
	// **Escape and the click-away reach it wherever it stands**: the header hands
	// its own `escape`/`click_away`/`close` over, the screen its own, and the App
	// asks both (`App.svelte`: `settings?.escape()`, `settings?.click_away(e)`).
	assert.match(head, /return effort\?\.escape\(\) \?\? false/, "the header asks its control")
	assert.match(head, /effort\?\.click_away\(e\)/, "and hands it a click elsewhere")
	assert.match(head, /effort\?\.close\(\)/, "and closes it with the chat")
	// **The warning band is the dial's own** (the owner's ruling, 2026-09-28: *this
	// warning shouldn't show up in people<>people conversations or group chats
	// where lyra is only participating*): the band under the header is gated by the
	// same predicate the control is, so a room with people never wears it — there
	// the fact is the control's own amber ink, on the settings screen.
	assert.match(
		head,
		/\{#if \$thinking_changed && box_thread\(\$room\.members, \$room\.assistant, \$me\$\)\}/,
		"the notice stands only where the header is the dial"
	)
	assert.match(settings, /if \(effort\?\.escape\(\)\) return true/, "the screen asks its control first")
	assert.match(settings, /effort\?\.click_away\(e\)/, "and hands it a click elsewhere")
})
