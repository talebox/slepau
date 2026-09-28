/**
 * **The phone's two screens** (`lib/screens.js`, `lib/env.js`'s `phone`) and
 * the owner's ruling behind them (2026-09-27): *touch decides everything;
 * width decides nothing*. On a **coarse pointer** the list is home — a tap
 * enters the chat, a back mark (and the browser's own back) returns to the
 * list; on a **fine pointer**, at every width, the drawer is a column beside
 * the chat with the switcher at its top.
 *
 * The pure rules are held here. The shape they draw is pinned where it lives
 * for the two ways this ruling dies quiet: a width query creeping back into
 * the drawer's placement, and a pick that forgets to leave the list.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { chat_entry, SCREEN, screen_in, SETTINGS, settings_entry } from "./lib/screens.js"

const island = (name) => readFileSync(new URL(`./${name}`, import.meta.url), "utf8")

const app = island("App.svelte")
const drawer = island("Sidebar.svelte")
const head = island("Header.svelte")
const settings = island("ChatSettings.svelte")
const env = island("lib/env.js")
const room = island("store/room.js")
const sheet = island("index.scss")

test("an entry is ours, inside whatever the shell already holds", () => {
	assert.equal(SCREEN, "tavla_screen")
	assert.deepEqual(chat_entry(null), { tavla_screen: "chat" }, "an entry with nothing under it")
	assert.deepEqual(
		chat_entry({ overlay: true, scroll: 3 }),
		{ overlay: true, scroll: 3, tavla_screen: "chat" },
		"the shell's own state rides with it — a lightbox over a chat keeps its flag"
	)
})

test("a popped entry lands on the list unless it says chat", () => {
	assert.equal(screen_in(chat_entry({})), "chat")
	assert.equal(screen_in(null), "list", "the entry the app booted on")
	assert.equal(screen_in({}), "list")
	assert.equal(screen_in({ overlay: true }), "list", "the shell's own push is not a chat")
	assert.equal(screen_in({ tavla_screen: "elsewhere" }), "list", "a stale mark is not a chat")
	// **The chat's own settings screen is the third** (the owner's ruling): it
	// sits *on* the chat's entry — opening it pushes one, leaving it pops back
	// onto the chat — so the browser's back and its own mark land the same way.
	assert.equal(SETTINGS, "settings")
	assert.deepEqual(settings_entry({ overlay: true }), { overlay: true, tavla_screen: "settings" })
	assert.equal(screen_in(settings_entry(null)), "settings")
	assert.equal(screen_in(settings_entry(chat_entry({}))), "settings", "it keeps the chat under it")
})

test("the one predicate is the pointer, and every reader asks it", () => {
	assert.match(env, /export const COARSE = "\(pointer: coarse\)"/)
	assert.match(env, /export const phone = readable\(/, "one live reading of it")
	for (const [what, src] of [
		["the App", app],
		["the drawer", drawer],
		["the header", head],
	]) {
		assert.match(src, /import \{ phone \} from "\.\/lib\/env\.js"/, `${what} reads it`)
		assert.match(src, /\$phone/, `${what} asks the one predicate`)
	}
	assert.ok(!/\bnarrow\b/.test(app + drawer + head), "no width notion survives beside it")
	// The drawer's placement is the touch line's, at both ends of the list.
	assert.match(sheet, /@media \(pointer: coarse\) \{\n\t\.sidebar > \.swap \{\n\t\torder: 3;/)
	assert.match(sheet, /@media \(pointer: coarse\) \{\n\t\tposition: absolute;\n\t\tinset: 0;/)
	assert.ok(!/min\(82%, 18rem\)/.test(sheet), "no panel width to cap")
	assert.ok(!/sidebar-backdrop/.test(sheet + drawer), "a list that is home has no backdrop to tap")
})

test("phone: the list is home and the chat stands down, not over", () => {
	assert.match(app, /class:list-front=\{\$phone && \$sidebar_open\}/, "the class is the phone's screen")
	// The `&` is the whole sheet's nest under `main.tavla` (the file opens one
	// `main.tavla {` and never closes it until the end): without it this
	// compiles to `main.tavla main.tavla.list-front` — a dead selector, and a
	// chat that never stands down (measured: the phone lane's first wait).
	assert.match(sheet, /&\.list-front \.chat-area \{\n\tvisibility: hidden;/)
	const at = sheet.indexOf("&.list-front .chat-area {")
	const hider = sheet.slice(at, at + 160)
	assert.ok(!/display: none/.test(hider), "a scroll survives the trip (visibility, not display)")
})

test("a tap enters the chat; both backs land on the list", () => {
	// A pick on a phone leaves the list: the chat takes the screen.
	assert.match(drawer, /if \(\$phone\) enter_chat\(\)/, "a row enters the chat")
	// The store's two ends: one entry pushed on entering, popped by the mark.
	assert.match(room, /export const sidebar_open = writable\(true\)/, "it stands at boot")
	assert.match(room, /history\.pushState\(chat_entry\(history\.state\), "", location\.href\)/)
	assert.match(room, /if \(get\(phone\) && screen_in\(history\.state\) === "chat"\) \{/)
	assert.match(room, /history\.back\(\)/, "the mark takes the browser's own road")
	// …and the browser's own back reads the same entry (`App.svelte`).
	assert.match(app, /on:popstate=\{on_window_pop\}/)
	assert.match(app, /settings_open\.set\(at === "settings"\)/, "a popped entry says which screen")
	assert.match(app, /sidebar_open\.set\(at === "list"\)/)
	// The mark, where a desk's ☰ stands — and the same name the surface had.
	assert.match(head, /\{\$phone \? "←" : "☰"\}/)
	assert.match(head, /if \(\$phone\) show_list\(\)/)
})

test("the chat's settings screen is a screen, not a panel, on a phone", () => {
	// The owner's ruling: on a coarse pointer the chat's settings **take the
	// pane** — the chat stands under them (`main.tavla`'s sheet) — and they are
	// one history entry deep, so the browser's own back lands on the chat again.
	// On a desk none of this happens: the screen is simply the pane the drawer's
	// column stands beside, and the drawer is not the history at all.
	assert.match(room, /export const settings_open = writable\(false\)/, "the state is the store's")
	assert.match(room, /if \(get\(phone\) && screen_in\(history\.state\) !== SETTINGS\) \{/, "one entry per open")
	assert.match(room, /history\.pushState\(settings_entry\(history\.state\), "", location\.href\)/)
	assert.match(room, /if \(get\(phone\) && screen_in\(history\.state\) === SETTINGS\) \{/, "popped by the way out")
	// A phone's list goes behind the chat when the screen opens: one screen
	// cannot stand over another.
	assert.match(room, /export function open_settings\(\) \{\n\tif \(get\(phone\)\) sidebar_open\.set\(false\)/)
	// It is drawn over the pane, and it is not a sliding panel: no backdrop, no
	// width to cap, no `position: fixed` glass over the chat.
	assert.match(app, /class:settings-front=\{\$settings_open\}/)
	assert.match(
		sheet,
		/&\.settings-front \.chat-area > :not\(\.settings\) \{\n\tvisibility: hidden;/,
		"the chat stands *under* the screen"
	)
	const at = sheet.indexOf("&.settings-front .chat-area > :not(.settings) {")
	assert.ok(!/display: none/.test(sheet.slice(at, at + 160)), "its draft and scroll survive (visibility, not display)")
	assert.match(app, /\{#if \$settings_open\}[\s\S]{0,900}<ChatSettings bind:this=\{settings\}/)
	assert.match(settings, /position: absolute;\n\t\tinset: 0;/, "the screen covers the pane")
	assert.ok(!/class="panel"/.test(settings), "a screen is not a panel")
	assert.ok(!/backdrop/.test(settings), "and a screen has no backdrop to tap")
	// The head's way out is the phone's back mark, the desk's ✕ — the same
	// grammar as the chat's own header.
	assert.match(settings, /\{\$phone \? "←" : "✕"\}/)
})
