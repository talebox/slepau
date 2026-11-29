/**
 * The shell's first screen, exercised the way `index.html` does.
 *
 * `shell.js` is plain JS with no bundler, injected behind the app's own page,
 * and its one job before the SPAs is the first-run words. Those words are the
 * behaviour a person reads, so they get a test — and the static `index.html`
 * they rewrite is checked to agree, because a JS failure (or a reader that
 * never runs it) shows that page verbatim. Run by `app check` beside
 * `bridge.test.js`.
 *
 * The scan path is stubbed the way the bridge is: `shell_state` says whether
 * the platform has a scanner (so the button is honest about being there at
 * all), and `scan` answers with a string, a cancel (`null`), or a refusal —
 * the three answers a phone gives, each of which lands somewhere a person can
 * read. What comes back is a string and nothing else: the field takes it, and
 * Continue is what asks the core.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

/** One element, with just what the shell touches */
const make = (id, parts = {}) => ({
	id,
	hidden: true,
	textContent: "",
	className: "",
	value: "",
	placeholder: "",
	type: "",
	inputMode: "",
	disabled: false,
	addEventListener() {},
	querySelector: (sel) => parts[sel] ?? null,
	querySelectorAll: () => [],
	focus() {},
})

/** The two sections' inner spans, so `relabel` has something to rewrite */
const lead = make("lead")
const label = make("label")
const hint = make("hint")
const ready_lead = make("ready-lead")
ready_lead.firstChild = { nodeType: 3, textContent: "Home is " }
const change_buttons = [make("one"), make("two")]
const scan_row = make("scan-row")

/** The form's own submit, captured the way a browser hands it over */
const form_events = {}
const form_node = make("form-node")
form_node.addEventListener = (type, cb) => {
	form_events[type] = cb
}

const by_id = new Map([
	["step-node", make("step-node", { ".lead": lead, label, ".hint": hint })],
	["step-login", make("step-login")],
	["step-ready", make("step-ready", { ".lead": ready_lead })],
	["error", make("error")],
	["status", make("status")],
	["node", make("node")],
	["scan-row", scan_row],
	["scan", make("scan")],
	["form-node", form_node],
])

const click_handlers = []
globalThis.document = {
	getElementById: (id) => by_id.get(id) ?? null,
	querySelectorAll: (sel) =>
		sel === 'button[data-action="change-node"]' ? change_buttons : [],
	addEventListener: (type, cb) => {
		if (type === "click") click_handlers.push(cb)
	},
}
globalThis.location = { pathname: "/", hash: "", href: "" }
globalThis.history = { replaceState() {} }
globalThis.localStorage = { getItem: () => null }

// What the bridge is asked, and what it answers. A phone boots with a
// scanner; a desktop boots without one (the row then stays hidden).
const calls = []
const shell_state = {
	family: { root: null, name: null, at: null, signed_in: false },
	pending: null,
	scan: false,
	// The pose `commands::shell_state` flattens in (`docs/vidni.md` §1); a
	// desktop's answer, and what a device whose Kotlin side did not answer is
	// drawn as (`commands.rs::hardware`).
	pose: "hand",
}
let scan_reply = () => Promise.resolve(null)
globalThis.__talebox__ = {
	invoke(cmd, args) {
		calls.push({ cmd, args })
		if (cmd === "shell_state") return Promise.resolve(shell_state)
		if (cmd === "scan") return scan_reply()
		if (cmd === "family_set") return Promise.resolve({})
		return Promise.reject(`unexpected command ${cmd}`)
	},
	on_pending() {},
}

// An app page's script, not a module: the IIFE runs at load, exactly as the
// webview runs it
new Function(readFileSync(new URL("./shell.js", import.meta.url), "utf8"))()

const tick = () => new Promise((resolve) => setImmediate(resolve))
/** The hand-over paints its section first and moves after 100 ms. */
const delay = () => new Promise((resolve) => setTimeout(resolve, 150))
const node = by_id.get("node")
const error_box = by_id.get("error")
const status_box = by_id.get("status")
const click = (action) => {
	for (const handler of click_handlers)
		handler({ target: { dataset: { action } } })
}
const submit = () => form_events.submit({ preventDefault() {}, target: form_node })

// The pasted thing is one string, and it is never an address: the link or the
// blob carries the address, the key alone does not
const PLACEHOLDER = "The invite link, the invite blob, or the 64-hex key"
const HINT =
	"An invite link or the family key an admin sent you. A box at home also " +
	"needs its address — the invite link carries it. You only type this once."

// The box's pair link, the exact string `family.rs`'s own cells parse — a
// scan is that same string, so the two roads meet in one place
const PAIR =
	"https://home.example/pair?r=500f30ba1836c298af0dc2924aa5afee32b682160297d43a11f48131b7cdb68f&a=http://192.168.1.5:4000"

test("the first screen asks for a key or a link, never an address", () => {
	assert.equal(lead.textContent, "Which Talebox is yours?")
	assert.equal(label.textContent, "Family key or invite")
	const input = by_id.get("node")
	assert.equal(input.placeholder, PLACEHOLDER)
	assert.equal(input.type, "text")
	assert.equal(input.inputMode, "text")
	assert.equal(hint.textContent, HINT)
	assert.equal(ready_lead.firstChild.textContent, "Family: ")
	for (const button of change_buttons) assert.equal(button.textContent, "Change family")
})

test("the static page says what the runtime writes", () => {
	const html = readFileSync(new URL("./index.html", import.meta.url), "utf8")
	assert.ok(html.includes("Which Talebox is yours?"), "the static lead")
	assert.ok(html.includes("Family key or invite"), "the static label")
	assert.ok(html.includes(PLACEHOLDER), "the static placeholder")
	assert.ok(
		html.includes("An invite link or the family key an admin sent you."),
		"the static hint says what a person needs"
	)
	assert.ok(html.includes("the invite link carries it."), "…and where the address is")
	// The pre-key-first form is gone, not merely rewritten at runtime
	assert.ok(!html.includes("Home address"), "no address field")
	assert.ok(!html.includes("Where does your Talebox live?"), "no address question")
	assert.ok(!html.includes('type="url"'), "the field is not a URL field")
})

test("the scan button is on the page, hidden until a scanner is offered", () => {
	const html = readFileSync(new URL("./index.html", import.meta.url), "utf8")
	assert.ok(html.includes('data-action="scan"'), "the scan button is static HTML")
	assert.ok(
		html.includes('id="scan-row" hidden'),
		"…and starts hidden: a device the core names no scanner on shows nothing"
	)
	// A scan is good for exactly the key and the address; it is not a secret
	assert.ok(html.includes("carries no secret"), "the words say what a scan is")
})

test("a device with no scanner shows no button, and a phone shows one", async () => {
	// The boot said `scan: false` (this is how a desktop answers)
	await tick()
	assert.equal(scan_row.hidden, true, "no button where there is no scanner")

	// A phone's boot says `scan: true`; the next shell_state (a re-render)
	// is where the row turns on. `submit` is only the way to ask again.
	shell_state.scan = true
	submit()
	await tick()
	assert.equal(scan_row.hidden, false, "the phone gets its scan button")
})

test("the change-family path offers the same scan door", async () => {
	// `#change-node` re-renders the very same `#step-node`, so the scanner
	// rides with it — and the core's answer still decides whether it is drawn.
	click("change-node")
	assert.equal(scan_row.hidden, false, "the phone's family switch keeps the scanner")
	shell_state.scan = false
	submit()
	await tick()
	click("change-node")
	assert.equal(scan_row.hidden, true, "a device with no scanner: no button here either")
	shell_state.scan = true
})

test("a scan puts the code in the field, where the human can see it", async () => {
	node.value = ""
	scan_reply = () => Promise.resolve(PAIR)
	click("scan")
	await tick()
	assert.equal(node.value, PAIR, "the field holds exactly what the scanner read")
	assert.equal(error_box.hidden, true, "a scan is not an error")
	assert.match(status_box.textContent, /Scanned/, "…and it says so")
})

test("the scanned string is the one Continue hands the core", async () => {
	node.value = ""
	scan_reply = () => Promise.resolve(PAIR)
	click("scan")
	await tick()
	calls.length = 0
	submit()
	await tick()
	const set = calls.find((call) => call.cmd === "family_set")
	assert.ok(set, "Continue asks `family_set`")
	assert.equal(
		set.args.spec,
		PAIR,
		"the scan is the same string `Spec::parse` reads, by the same road"
	)
})

test("backing out of the scanner is an answer, not a dead end", async () => {
	node.value = ""
	scan_reply = () => Promise.resolve(null)
	click("scan")
	await tick()
	assert.equal(node.value, "", "nothing was read, so nothing is put in the field")
	assert.equal(error_box.hidden, true, "backing out is not a failure")
	assert.match(
		status_box.textContent,
		/No code scanned/,
		"…and the person is told the paste road is still there"
	)
})

test("a phone with no scanner is refused in a sentence, not a dead button", async () => {
	const reason =
		"This phone has no QR scanner — paste the invite link, the blob, or the key instead."
	scan_reply = () => Promise.reject(reason)
	click("scan")
	await tick()
	assert.equal(error_box.textContent, reason, "the refusal is shown verbatim")
	assert.equal(error_box.hidden, false)
})

test("a screen with no session is handed to the pairing pose, not a login form", async () => {
	// The owner's television (2026-11-29): discovery worked, the box was picked,
	// and this page sent it to `/login` — a keyboard's form, which a remote
	// cannot fill. A screen with no session must reach the web shell, whose first
	// frame is `<Pair />` (`web/apps/talebox/Shell.svelte:475`); `shell_state`
	// already answered the pose, so nothing here has to ask.
	shell_state.family = {
		root: "500f30ba1836c298af0dc2924aa5afee32b682160297d43a11f48131b7cdb68f",
		name: "losab_badub",
		at: ["http://192.168.1.10:4000"],
		signed_in: false,
	}
	shell_state.pose = "screen"
	globalThis.location.href = "http://localhost/"
	submit()
	await delay()
	assert.equal(
		globalThis.location.href,
		"/app",
		"the pairing pose's page (`protocol.rs:289`), where no session is `<Pair />`",
	)

	// …and a hand keeps the login app, which is the only page with
	// Register/Reset; a desktop must walk the same road it always has.
	shell_state.pose = "hand"
	globalThis.location.href = "http://localhost/"
	submit()
	await delay()
	assert.match(globalThis.location.href, /^\/login\?path=/, "a hand still signs in")

	shell_state.family = { root: null, name: null, at: null, signed_in: false }
	shell_state.pose = "hand"
})

test("a remembered room opens tavla's list, never the chat again", () => {
	// `open_notes` lands where the member left off (`talebox:last_path`), and a
	// notification's tap stores a chat's URL. But **back means back** lands on
	// the conversation list: if the WebView's Back ever runs past tavla onto this
	// page, re-opening the stored `?c=` would drop the member back into the very
	// chat they just left. The path is honoured; its room is dropped.
	globalThis.location.href = "http://localhost/"
	globalThis.localStorage.getItem = () => "/app/tavla?c=babab_dabab"
	click("open-notes")
	assert.equal(globalThis.location.href, "/app/tavla", "the room's query is dropped")
	// A shell path with no room is left exactly as it was — query and all.
	globalThis.location.href = "http://localhost/"
	globalThis.localStorage.getItem = () => "/app/chunk/notes?q=1#top"
	click("open-notes")
	assert.equal(globalThis.location.href, "/app/chunk/notes?q=1#top", "no room, nothing dropped")
	// Nothing remembered (or off the shell) is home.
	globalThis.location.href = "http://localhost/"
	globalThis.localStorage.getItem = () => null
	click("open-notes")
	assert.equal(globalThis.location.href, "/app", "home")
})
