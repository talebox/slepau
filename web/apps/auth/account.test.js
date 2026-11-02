/**
 * **The chat-alerts switch** (`Account.svelte`) — the one deliberate ask for
 * tavla's tab voice, on the device's own row of the account page (the Settings
 * the identity card reaches from every island). It is browser-shaped, so this
 * reads its source, the way `store.test.js` and `knob.test.js` next door pin
 * theirs.
 *
 * **Not `strip_comments` here** (`lint_islands.js`): its block-comment regex
 * reads this file's image-accepting `accept` attribute (a slash-star inside a
 * string) as an opening comment and blanks everything down to the next
 * close — the switch and the styles with it. The markup assertions need only
 * the HTML comments gone, so that is all this blanks.
 *
 * What is pinned is the ask's contract, not its mechanism: the switch is a real
 * `role="switch"` that reads the browser's answer, a denial is said rather than
 * pretended, and the whole strip stays out of the app — where tavla's voice is
 * `notify.rs` and there is no tab. The rule itself lives in
 * `@stores/alerts` and is held there
 * (`web/common/stores/alerts.test.js`); this file holds that the page uses it.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const source = readFileSync(new URL("./Account.svelte", import.meta.url), "utf8");
const account = source.replace(/<!--[\s\S]*?-->/g, (m) => m.replace(/[^\n]/g, ""));

test("the chat-alerts switch asks through the one rule, never the bare API", () => {
	assert.match(
		account,
		/import \{ shown, turn_off, turn_on \} from "@stores\/alerts"/,
	);
	assert.ok(!/requestPermission/.test(account), "the ask lives in @stores/alerts");
});

test("the switch reads the browser and says a denial", () => {
	assert.match(account, /role="switch"/, "a switch, not a link or a plain button");
	assert.match(account, /aria-checked=\{alerts === "on"\}/, "its state is the answer");
	assert.match(account, /on:click=\{toggle_alerts\}/);
	assert.match(account, /alerts === "denied"/, "a denial is said, never pretended");
	assert.match(account, /alerts === "unsupported"/, "a browser with no voice says so");
});

test("there is no tab voice in the app", () => {
	// Inside the tauri app tavla's voice is `notify.rs` and the tab's voice is
	// not built at all, so the switch has nothing to offer there.
	assert.match(account, /\{#if !in_app\}[\s\S]{0,1200}role="switch"/);
});

// ── background sound: the device's word about a hidden page ───────────
// `@stores/sound` keeps one media element and a crossing never pauses it; a
// *hidden page* is the device's call (`@stores/background`). The rule lives in
// the store (`web/common/stores/background.test.js`) and the gate in
// `sound.test.js`; this file holds that the page draws the switch from the
// store's own state, writes it through the store, and offers it in the app
// too — a webview has a hidden state, so it is not `in_app`-gated.
test("the background-sound switch is the device's own, and OFF is a real write", () => {
	assert.match(
		account,
		/import \{ background\$, turn as turn_background \} from "@stores\/background"/,
		"one rule, one store — never a bare localStorage key on the page",
	);
	assert.ok(!/localStorage/.test(account), "the wish lives in @stores/background");
	assert.match(account, /<h2>Background sound<\/h2>/, "a sibling of Chat alerts");
	assert.match(account, /aria-checked=\{\$background\$\}/, "its state is the store's");
	assert.match(
		account,
		/on:click=\{\(\) => turn_background\(!\$background\$\)\}/,
		"the tap writes the store, so the flip is live and survives a reload",
	);
	assert.match(account, /\$background\$ \? "On" : "Off"/, "the two states are named");
	assert.match(account, /\$background\$ \? "Keeps playing" : "Pauses away"/, "the row says what it does");
});

test("background sound is offered in the app too, unlike the tab voice", () => {
	// The alerts strip is `!in_app` because the tauri app has no tab voice. The
	// sound is not: a minimized webview is hidden just as a background tab is.
	const gated = account.match(/\{#if !in_app\}[\s\S]*?\{\/if\}/g) ?? [];
	for (const block of gated) {
		assert.ok(
			!block.includes("Background sound"),
			"the background-sound strip must stand inside the app as well",
		);
	}
});
