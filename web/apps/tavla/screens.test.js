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
import { chat_entry, landing_screen, PANEL, panel_entry, panel_in, room_on_screen, SCREEN, screen_in, SETTINGS, settings_entry } from "./lib/screens.js"

const island = (name) => readFileSync(new URL(`./${name}`, import.meta.url), "utf8")

const app = island("App.svelte")
const drawer = island("Sidebar.svelte")
const head = island("Header.svelte")
const settings = island("ChatSettings.svelte")
const row = island("ConvRow.svelte")
const env = island("lib/env.js")
const room = island("store/room.js")
const panels = island("store/panels.js")
const composer = island("Composer.svelte")
const attach = island("Attach.svelte")
const modal = readFileSync(new URL("../../common/comps/Modal.svelte", import.meta.url), "utf8")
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

test("a room's link lands on the room; the list is what a phone otherwise is", () => {
	// The reported bug: a tap on a chat notification landed on the list with the
	// room highlighted, because the link moved the island and never the phone's
	// screen (`store/views.js::current_id` was set; nothing entered the chat).
	// The rule, and nothing about how a component draws it.
	const ROOM = "babab_dabab"
	const NODE = "babab-babab-babab-babab"
	assert.equal(landing_screen(`?c=${ROOM}`, true), "chat", "a phone's link enters the room")
	assert.equal(landing_screen(`?c=${ROOM}&n=${NODE}`, true), "chat", "the key rides its room")
	assert.equal(landing_screen("", true), "list", "a link that names nothing lands on home")
	assert.equal(landing_screen("?c=dabab", true), "list", "a shape the box never mints")
	assert.equal(landing_screen(`?n=${NODE}`, true), "list", "a bare key is nobody's room")
	assert.equal(landing_screen(`?c=${ROOM}`, false), "list", "a desk draws the room beside the drawer")
})

test("a phone's link landing leaves the list under the chat", () => {
	// The owner's ask, 2026-10-09 (the follow-up to the link landing below):
	// *back should go to the conversation list*. A link lands on the entry the
	// shell navigated to — a **list** screen — and the chat's entry must be
	// **stacked** on it, exactly as a row's tap stacks it, so Back returns to the
	// list. The old rule *marked* that entry as the chat, which left nothing
	// beneath: Back ran past tavla, and the shell's `open_notes` read the stored
	// room URL back and returned the member to the same chat.
	const ROOM = "babab_dabab"
	const landed = { key: "1700000000000" } // the shell's own push — never a chat
	assert.equal(screen_in(landed), "list", "what a link lands on is a list screen")
	assert.equal(landing_screen(`?c=${ROOM}`, true), "chat", "…and the link enters the room")
	assert.equal(screen_in(chat_entry(landed)), "chat", "the chat stands *on* it, not in its place")
})

test("a held room is not an open one while the list is the screen", () => {
	// The second face of the same report: *even though I'm in the sidebar the
	// app still thinks I'm inside the room* — its dot cleared and it marked the
	// room read. The rule: what is drawn decides (`lib/screens.js`), and the
	// store applies it (`store/room.js::shown_room`).
	const ROOM = "babab_dabab"
	assert.equal(room_on_screen(ROOM, true, false), ROOM, "the chat is the phone's screen")
	assert.equal(room_on_screen(ROOM, true, true), null, "the phone's list is home")
	assert.equal(room_on_screen(ROOM, false, true), ROOM, "a desk's drawer is a column beside the chat")
	assert.equal(room_on_screen(ROOM, false, false), ROOM, "and its chat is drawn at every width")
	assert.equal(room_on_screen(null, true, true), null, "a draft is no room")
	assert.equal(room_on_screen(null, false, false), null)
	assert.equal(room_on_screen(undefined, false, false), null)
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

test("the phone's list keeps the gear, so its head pays the corner", () => {
	// The owner's ask, 2026-10-04: *since on a phone this is a main screen can we
	// have the main gear stay put (on the right corner [and clickable]) instead of
	// shifting as this drawer was a dialogue?* The doctrine's own test says the
	// same (`docs/ui/chrome.md`): the gear **is** tappable here — it is the way out
	// of the list — so the list is **furniture**, and furniture pays the notch. A
	// berth is the wrong answer twice: it rolls the gear out of the corner it
	// parks in, and a berthed gear takes no taps (`Machine.svelte`).
	assert.ok(!/<Takeover/.test(drawer), "no berth in the list")
	assert.ok(!/comps\/Takeover/.test(drawer), "and no reader of it either")
	// What pays is **the one line** that reaches the corner — the head row, whose
	// right end the parked gear stands on — and, with it, **the row right under
	// it** (the owner's ask, 2026-10-04: *the first conversation should also shift
	// along with the search*): the crescent reaches into that row too, so the two
	// share one edge. Both wear the class, and both only on a phone: on a desk the
	// drawer is the screen's left edge and the gear's corner is tavla's right one
	// (`corner`, `@stores/registry`).
	assert.match(drawer, /<div class="sidebar-top" class:notch-clear=\{\$phone\}>/)
	assert.match(drawer, /<aside class="sidebar" class:serration-pad=\{!\$phone\}>/)
	// One place decides which row that is — `notch_head`, and it follows the row
	// that *stands first on the screen*: the first drawn row at `i === 0`, except
	// on a phone on People, where the group door is lifted to the head
	// (`.pinned`) and the crescent reaches that instead (owner, 2026-10-05: *the
	// new group chat button … needs the gear control instead of the first element
	// in the chat*). Both writers of a row wear it — `ConvRow` and the fresh rows
	// — and every call site hands it the row.
	assert.match(
		drawer,
		/const notch_head = \(row, i\) => \$phone && \(door_lifted \? !!row\?\.group : i === 0\)/
	);
	assert.match(drawer, /\$: door_lifted = pinned && listed\.some/, "the lifted door is the head");
	assert.match(drawer, /class:notch-clear=\{notch_head\(hit, i\)\}/, "the first hit of a search");
	assert.match(drawer, /notch_clear=\{notch_head\(r, i\)\}/, "the first chat's row");
	assert.match(drawer, /class:notch-clear=\{notch_head\(r, i\)\}/, "and the fresh rows");
	assert.ok(!/notch_head\(i\)/.test(drawer), "no call site decides without the row");
	assert.match(row, /export let notch_clear = false/)
	assert.match(row, /class:notch-clear=\{notch_clear\}/)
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
	// The store's two ends: one entry written on entering — **pushed**, so the
	// entry a link landed on (a list screen) stays beneath the chat — popped by
	// the mark.
	assert.match(room, /export const sidebar_open = writable\(true\)/, "it stands at boot")
	assert.match(
		room,
		/history\.pushState\(chat_entry\(history\.state\), "", location\.href\)/,
		"the chat stacks on the list, link and tap alike"
	)
	assert.ok(!/replaceState/.test(room), "a link-landed chat is stacked, never marked in place")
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

test("a picker is a panel on its own entry: back closes it and leaves the chat", () => {
	// **The reported bug** (owner, 2026-11-10, the release app on Android): the
	// media picker took the screen as a modal dialog, the back gesture popped the
	// *chat's* entry, the list came up and the chat stood down under it — and the
	// picker stayed up, painting over the list with every touch dead. One layer at
	// a time: `MainActivity.kt` walks the webview's history on Back, so the
	// gesture is a pop; `App.svelte::on_window_pop` read the entry as a screen;
	// `index.scss` stood the chat down; and the dialog, still open, kept its
	// `:modal` hold on a document nothing could reach.
	//
	// So a picker's open state is a store the pop reads, and the entry it pushes
	// is the chat's own with the panel's name beside it: one back, one pop, one
	// close, and the chat still where it was.
	assert.equal(PANEL, "tavla_panel")
	assert.deepEqual(
		panel_entry(chat_entry({}), "media"),
		{ tavla_screen: "chat", tavla_panel: "media" },
		"the panel's entry is the chat's, with a name beside its screen"
	)
	assert.equal(screen_in(panel_entry(chat_entry({}), "media")), "chat", "the chat is still under it")
	// The pop that closes the picker lands on the chat's entry: no panel, and the
	// screen the picker was opened over.
	assert.equal(panel_in(chat_entry({})), null, "a pop onto the chat closes the picker")
	assert.equal(screen_in(chat_entry({})), "chat", "and leaves the chat on screen")
	assert.equal(panel_in(panel_entry(chat_entry({}), "emoji")), "emoji", "the emoji door is a panel too")
	for (const state of [null, {}, { overlay: true }, { tavla_panel: "" }])
		assert.equal(panel_in(state), null, `not ours: ${JSON.stringify(state)}`)
	// One store, written by the two doors and read by the App's one pop reader.
	assert.match(panels, /export const panel\$ = writable\(null\)/)
	assert.match(panels, /history\.pushState\(panel_entry\(history\.state, name\), "", location\.href\)/)
	assert.match(panels, /if \(get\(phone\) && panel_in\(history\.state\)\) \{/, "popped by the way out")
	assert.match(panels, /history\.back\(\)/, "the way out takes the browser's own road")
	assert.match(
		app,
		/function on_window_pop\(e\) \{\n\t\t\/[\s\S]{0,1200}?pop_panel\(e\.state\)\n\t\tif \(!\$phone\) return/,
		"the panel is read off the entry, before the screens and on every device"
	)
	assert.match(app, /<svelte:window[^>]*on:popstate=\{on_window_pop\}/)
	// Both doors draw from it — no local flag a pop cannot reach.
	assert.match(composer, /\{#if \$panel\$ === "media"\}[\s\S]{0,900}<MediaPicker/)
	assert.match(composer, /on_click=\{\(\) => open_panel\("media"\)\}/)
	assert.ok(!/picker_open/.test(composer), "the media picker's local flag is gone")
	assert.match(attach, /\{#if \$panel\$ === "emoji"\}[\s\S]{0,400}<Emojis/)
	assert.ok(!/let open = false/.test(attach), "the emoji door's local flag is gone")
})

test("…and an overlay that is up anyway takes its own touch", () => {
	// **The dead layer itself** (`Modal.svelte`). The top layer escapes an
	// ancestor's `visibility: hidden`, so a dialog stays on screen over a
	// stood-down chat — but `pointer-events` is *inherited*, so the chat's `none`
	// followed the dialog in and the only surface on screen answered nothing,
	// while `:modal` held the rest of the document inert. Measured on a
	// `list-front` page: the dialog's computed `pointer-events` was `none` and a
	// real tap inside it reached nothing. A dialog is the surface on top, so it
	// is the surface that takes the touch.
	assert.match(modal, /\.modal \{\n\t\tposition: fixed;\n[\s\S]{0,1400}?pointer-events: auto;/)
})

test("the phone's chats stack up from the floor, and the doors keep theirs", () => {
	// The turn (`lib/rooms.js::thumb_rows`) puts the newest chat last and the
	// doors keep the floor — but a door carries `margin-top: auto`, which spends
	// the free space *between* the chats and them: a household of three drew its
	// three rows at the top of a tall empty list with `New group chat` alone at
	// the foot, so the chat the thumb reached for was as far from it as before
	// (owner, 2026-10-05, looking at exactly that screen). The armed list moves
	// that margin to the row drawn first — chats, then the doors, at the foot,
	// with the space left over above them — and the doors give theirs up.
	//
	// `.pinned` is the same flag `lib/pin.js` opens the list with (`pin.test.js`
	// drives the action), so the layout and the scroll can never disagree about
	// which list is the armoured one, and a desk (no `$phone`) is never armed.
	assert.match(
		drawer,
		/\$: pinned = \$phone && !searching && !group_picking/,
		"only a phone's standing list is armed"
	);
	assert.match(
		drawer,
		/<nav class="conv-list" class:pinned=\{pinned\} use:pin=/,
		"the nav says so, beside the pin it names"
	);
	// The first-drawn row, whatever drew it — `:first-child` is unscoped on
	// purpose: after the turn that row is a `ConvRow` (another component's
	// element, which this component's hash is not on).
	assert.match(
		drawer,
		/\.conv-list\.pinned > :global\(:first-child\) \{\n\t\tmargin-top: auto;/,
		"the free space sits above the chats"
	);
	assert.match(
		drawer,
		/\.conv-list\.pinned \.conv-item\.new-thread[\s\S]{0,160}?margin-top: 0;/,
		"giving up the floor's own auto margin"
	);
	// **Only the group door leaves the foot** (owner, 2026-10-05: *I said the new
	// group chat button NOT the new chat with Lyra button*). Hers is the begin a
	// hand reaches for on her tab, so it stays the last row the chats run into —
	// and every `order` in this sheet names `new-group` and nothing else: the
	// door's own lift, and the picker's way out of it, which stands where the door
	// stands (owner, 2026-10-06: *exit button should always be where the new group
	// chat button is*; `Sidebar.svelte`'s `.lifted`, and the exit's own cell in
	// `settings.test.js`).
	const raises = [...drawer.matchAll(/[^{}\n]*\{[^{}]*order: -1;/g)].map((m) => m[0]);
	assert.equal(raises.length, 2, "the door and its way out are the rows that raise");
	for (const raise of raises) {
		assert.match(raise, /\.conv-item\.new-group/, `the group door goes up: ${raise}`);
		assert.ok(!/new-thread/.test(raise), `and her row does not: ${raise}`);
	}
	// The footer keeps the floor it was given: the switch line, under the list.
	assert.match(sheet, /@media \(pointer: coarse\) \{\n\t\.sidebar > \.swap \{\n\t\torder: 3;/);
});

test("only the chats scroll: a door is stuck to the drawer's own edge", () => {
	// Owner, 2026-10-05: *the new chat with Lyra shouldn't scroll with
	// everything else … the only thing scrolling should be the conversations*.
	// The list is the scroller, and a door is the drawer's furniture: it takes a
	// sticky edge of its own — the foot, or the head for the group door on a
	// phone — with the drawer's own ground under it, so rows moving past it do
	// not read through it.
	const doors =
		/\.conv-item\.new-thread,[^}]*\}/.exec(drawer)?.[0] ?? "(no door rule)";
	assert.match(doors, /position: sticky;/, `a door is stuck: ${doors}`);
	assert.match(doors, /bottom: 0;/, "to the foot it stands at");
	assert.match(
		doors,
		/background: var\(--background-alt/, "over the drawer's own ground"
	);
	// …and the one a phone lifts to the head pins to that edge instead.
	assert.match(
		drawer,
		/\.conv-list\.pinned \.conv-item\.new-group \{[^}]*top: 0;[^}]*bottom: auto;/,
		"lifted, it pins to the head"
	);
	// The scrollers are still the list's alone: the search row and the switch
	// line are the drawer's own children, outside `nav.conv-list`.
	assert.match(drawer, /<nav class="conv-list"/);
	assert.equal((drawer.match(/overflow-y: auto/g) ?? []).length, 0, "the sheet scrolls nothing");
});
