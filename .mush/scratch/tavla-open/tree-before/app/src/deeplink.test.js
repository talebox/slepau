/**
 * The `talebox://` door, exercised the way `shell.js` runs it.
 *
 * A shared pair link is the *same string a paste carries*, so this door adds
 * no parser and no format — the core parses it and hands back a verdict (the
 * family's spoken name or its own refusal sentence), and `shell.js` decides
 * what to do. These tests drive that decision with a stubbed event, plus the
 * refusal, the ask before a switch, and the cold-start read.
 *
 * The last test is a source guard: the Android intent-filter and the
 * `.desktop` handler are the half of the door no JS can call, so they are
 * pinned by reading them, the way `bridge.test.js` pins the routing table.
 * Run by `app check` beside the other `app/src/*.test.js`.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const SHELL = readFileSync(new URL("./shell.js", import.meta.url), "utf8")

const KEY = "500f30ba1836c298af0dc2924aa5afee32b682160297d43a11f48131b7cdb68f"
const OTHER = "ab".repeat(32)
const PAIR = `talebox://pair?r=${KEY}&a=http://192.168.1.5:4000`

/** Let the shell's promise chains settle */
const tick = () => new Promise((resolve) => setImmediate(resolve))

/** One element, with just what the shell touches */
const make = (id) => ({
	id,
	hidden: true,
	textContent: "",
	className: "",
	value: "",
	placeholder: "",
	type: "",
	inputMode: "",
	disabled: false,
	onclick: null,
	parts: {},
	addEventListener() {},
	querySelector(sel) {
		return this.parts[sel] ?? null
	},
})

/**
 * Loads `shell.js` once with a fake DOM and a fake bridge, and returns the
 * handles a test needs: the recorded `invoke` calls, the event listeners the
 * deep-link block registered, and the elements it writes to.
 */
function boot({ state, current = null } = {}) {
	const calls = []
	const heard = {}
	const els = new Map()
	const add = (id) => {
		const el = make(id)
		els.set(id, el)
		return el
	}

	const node = add("step-node")
	node.parts[".lead"] = add("lead")
	node.parts["label"] = add("label")
	node.parts[".hint"] = add("hint")
	const ready = add("step-ready")
	const ready_lead = add("ready-lead")
	ready_lead.firstChild = { nodeType: 3, textContent: "Home is " }
	ready.parts[".lead"] = ready_lead
	add("step-login")
	const error = add("error")
	add("status")
	add("node")
	add("form-node")
	const link_note = add("link-note")
	const link_switch = add("link-switch")
	const link_keep = add("link-keep")
	const change_buttons = [add("one"), add("two")]

	globalThis.document = {
		getElementById: (id) => els.get(id) ?? null,
		querySelectorAll: (sel) =>
			sel === 'button[data-action="change-node"]' ? change_buttons : [],
		addEventListener() {},
	}
	globalThis.location = { pathname: "/", hash: "", href: "" }
	globalThis.history = { replaceState() {} }
	globalThis.localStorage = { getItem: () => null }

	globalThis.__talebox__ = {
		invoke: (cmd, args) => {
			calls.push([cmd, args])
			if (cmd === "shell_state") return Promise.resolve(state)
			if (cmd === "deep_link_current") return Promise.resolve(current)
			return Promise.resolve({})
		},
		on_pending() {},
		listen: (event, cb) => {
			;(heard[event] ||= []).push(cb)
		},
	}

	new Function(SHELL)()

	return {
		calls,
		error,
		link_note,
		link_switch,
		link_keep,
		calls_for: (cmd) => calls.filter(([c]) => c === cmd),
		fire: (event, payload) => (heard[event] ?? []).forEach((cb) => cb(payload)),
	}
}

const fresh = () => ({
	family: { root: null, name: null, at: null, signed_in: false },
})

test("an incoming scheme link configures, and the screen names the family", async () => {
	const app = boot({ state: fresh() })
	await tick()

	app.fire("talebox://pair", {
		seq: 1,
		url: PAIR,
		root: KEY,
		name: "losab_badub",
	})
	await tick()

	// Applied like a Continue: the URL reaches `family_set` verbatim …
	assert.deepEqual(app.calls_for("family_set"), [
		["family_set", { spec: PAIR }],
	])
	// … and the screen says which family it got
	assert.equal(app.link_note.hidden, false)
	assert.equal(app.link_note.textContent, "Family: losab_badub")
})

test("a scheme link the parser refuses shows its own sentence", async () => {
	const app = boot({ state: fresh() })
	await tick()

	const reason =
		"That link (talebox://pair) carries no 64-hex-digit family key — ask " +
		"your admin for the pair link, or the key itself."
	app.fire("talebox://pair", {
		seq: 1,
		url: "talebox://pair",
		root: null,
		name: null,
		reason,
	})
	await tick()

	assert.equal(app.error.textContent, reason, "the parser's sentence, unchanged")
	assert.equal(app.calls_for("family_set").length, 0, "nothing was configured")
})

test("already in another family, the link asks before switching", async () => {
	const app = boot({
		state: {
			family: { root: OTHER, name: "x", at: "http://a:1", signed_in: true },
		},
	})
	await tick()

	app.fire("talebox://pair", {
		seq: 1,
		url: PAIR,
		root: KEY,
		name: "losab_badub",
	})
	await tick()

	// Never a silent switch: the family is named, and nothing moved yet
	assert.match(app.link_note.textContent, /losab_badub/)
	assert.match(app.link_note.textContent, /another family/)
	assert.equal(app.link_switch.hidden, false)
	assert.equal(app.link_keep.hidden, false)
	assert.equal(app.calls_for("family_set").length, 0)

	// The confirm is the same `family_set` road the form takes
	app.link_switch.onclick()
	await tick()
	assert.deepEqual(app.calls_for("family_set"), [
		["family_set", { spec: PAIR }],
	])
})

test("a link naming the family you are already in moves nothing", async () => {
	const app = boot({
		state: {
			family: {
				root: KEY,
				name: "losab_badub",
				at: "http://a:1",
				signed_in: true,
			},
		},
	})
	await tick()

	app.fire("talebox://pair", {
		seq: 1,
		url: PAIR,
		root: KEY,
		name: "losab_badub",
	})
	await tick()

	assert.match(app.link_note.textContent, /already your family/)
	assert.equal(app.link_switch.hidden, true, "nothing to confirm")
	assert.equal(app.calls_for("family_set").length, 0)
})

test("a cold start's link is taken once, and the same link again is not re-applied", async () => {
	const app = boot({
		state: fresh(),
		// the URL the OS handed over before any page existed
		current: { seq: 7, url: PAIR, root: KEY, name: "losab_badub" },
	})
	await tick()
	await tick()

	assert.deepEqual(app.calls_for("family_set"), [
		["family_set", { spec: PAIR }],
	])

	// The event that fired while the page was loading is the same seq
	app.fire("talebox://pair", {
		seq: 7,
		url: PAIR,
		root: KEY,
		name: "losab_badub",
	})
	await tick()
	assert.equal(app.calls_for("family_set").length, 1, "one link, one apply")
})

test("the scheme is registered: manifest, config and desktop file", () => {
	const manifest = readFileSync(
		new URL(
			"../src-tauri/gen/android/app/src/main/AndroidManifest.xml",
			import.meta.url,
		),
		"utf8",
	)
	assert.ok(
		manifest.includes('android:name="android.intent.action.VIEW"'),
		"a VIEW intent-filter",
	)
	assert.ok(
		manifest.includes('android:name="android.intent.category.BROWSABLE"'),
		"browsable",
	)
	assert.ok(
		manifest.includes('android:name="android.intent.category.DEFAULT"'),
		"default",
	)
	assert.ok(
		manifest.includes('android:scheme="talebox"'),
		"the talebox scheme",
	)
	assert.ok(/launchMode="singleTask"/.test(manifest), "the warm intent lands")
	// The one parser takes the same string on the scheme as on the paste
	assert.ok(
		manifest.includes("DEEP LINK PLUGIN. AUTO-GENERATED. DO NOT REMOVE."),
		"the filter is in the block the plugin keeps",
	)

	const conf = JSON.parse(
		readFileSync(
			new URL("../src-tauri/tauri.conf.json", import.meta.url),
			"utf8",
		),
	)
	assert.deepEqual(conf.plugins["deep-link"].desktop.schemes, ["talebox"])
	assert.deepEqual(conf.plugins["deep-link"].mobile, [{ scheme: ["talebox"] }])

	const desktop = readFileSync(
		new URL("../pkg/talebox.desktop", import.meta.url),
		"utf8",
	)
	assert.match(desktop, /MimeType=x-scheme-handler\/talebox;/)
	assert.match(desktop, /Exec=talebox-app %u/)
})
