/**
 * **The device's pose** — `hand` or `screen` (`docs/vidni.md` §1).
 *
 * The pose is a **device fact**: it describes this box's hardware, replicates to
 * nobody, and is not the family's business. It has two halves and each has one
 * owner:
 *
 *   the word      the member's — `auto | screen | hand`, stored in the app's
 *                 `device.json` beside `device.key`, written by the account
 *                 page's row (`@stores/bridge::device_word`);
 *   the hardware  Kotlin's, read once per boot (`Vidni.kt`), and turned into
 *                 the answer by Rust's one pure `resolve` — the page decides
 *                 nothing, it draws `pose` and obeys.
 *
 * **A browser has no hardware answer** — a user-agent string cannot say
 * whether a touchscreen is in the room — so a browser is never *forced* to be
 * a screen: `screen` or `hand` is the person's word, offered on the account
 * page like the app's row. The word is kept in `localStorage`, exactly as
 * `@stores/background` keeps its wish, and is taken at the tab's next load (a
 * page that is a screen has no settings row to come back through, so the seam
 * is the load itself). The pixel lane also runs the bundle in chromium, so the
 * word is what a shot sets. The app answers the file; a browser, only itself.
 * The table itself is Rust's, tested in `core::vidni`, and is not spelled a
 * second time here: the three words are `cue.js::POSE_WORDS` (the wire's closed
 * vocabulary, which `db/cue.rs` owns), read and not copied.
 */
import { get, writable } from "svelte/store";
import { POSE_WORDS } from "../../apps/talebox/cue.js";
// **The act a word becomes is the wire's table** (`cue_acts.js::act_of`), not a
// second spelling of `Pose` here. From the leaf rather than the barrel because
// `expiry.test.js` reads the import above as the words' one home.
import { act_of } from "../../apps/talebox/cue_acts.js";
import { app_info, device_word, in_app, screen_awake } from "./bridge.ts";
import { CHUNK } from "./resources/chunk.ts";
import { send } from "./wire.js";
import { mint_id } from "../../apps/tavla/lib/ids.js";

/** This device's word, in a browser's own store. */
export const KEY = "talebox:pose";
export const WORDS = POSE_WORDS;

/**
 * **This device's name**, in a browser's own store — the id a cue is
 * addressed to (`docs/vidni.md` §7.1: the row is `stage/{device}`, and there is
 * no `cue` row). In the app it is the
 * shell's `ShellState::device` (`babab-dabab`, the name every entry the device
 * queues is signed under); a browser has none, so it mints one and keeps it,
 * exactly as it keeps the pose *word* and for the same reason — the pixel lane
 * runs the bundle in chromium. A minted id is only ever a `from` and a row's
 * address; it is never a credential.
 */
export const DEVICE_KEY = "talebox:device";

/** The device's store — or `null` where even the read throws. */
const device = () => {
	try {
		return globalThis.localStorage;
	} catch {
		return null;
	}
};

/** The word this browser was last told to be; `auto` when it never said. */
export function held(store = device()) {
	try {
		const v = store?.getItem(KEY);
		return WORDS.includes(v) ? v : "auto";
	} catch {
		return "auto";
	}
}

/** Keep the browser's word. A store that refuses is said, never swallowed. */
export function keep(word, store = device()) {
	const next = WORDS.includes(word) ? word : "auto";
	try {
		store?.setItem(KEY, next);
	} catch (e) {
		console.warn("talebox: couldn't save the pose word:", e);
	}
	return next;
}

/** The device id this browser was told it is; `""` when it never said. */
export function held_device(store = device()) {
	try {
		return store?.getItem(DEVICE_KEY) || "";
	} catch {
		return "";
	}
}

/** Keep this browser's device id — a fresh one, when it has never had one. */
export function keep_device(id, store = device()) {
	const next = String(id || "");
	try {
		store?.setItem(DEVICE_KEY, next);
	} catch (e) {
		console.warn("talebox: couldn't save the device id:", e);
	}
	return next;
}

/** The name a browser gives itself when nothing told it one: two proquints
 *  with a dash, the shell's own shape (`babab-dabab`). */
export const fresh_device = () => mint_id().replace("_", "-");

/**
 * **What a browser's word means**: `screen` is a screen — the lane's spelling,
 * with the hardware half left to the unit test — and anything else is a hand.
 * Not `resolve` again: that table is Rust's, and a second copy here could only
 * drift from the one that ships.
 */
export const browser_pose = (word) => (word === "screen" ? "screen" : "hand");

/** The word in force, the pose drawn, whether a hand could drive it, and the
 *  device's own name (the id a cue is addressed to). */
export const word$ = writable(held());
export const pose$ = writable(browser_pose(held()));
export const touch$ = writable(false);
export const device$ = writable("");

/**
 * **This window is a screen, or it is not** (`commands::screen_awake`): the
 * pose's fact, said to the one side that owns the window. A screen is a wall
 * display nobody touches, so the display must not dim mid-album; a hand is a
 * phone in a pocket, so it sleeps. **A hand clears the flag** — it must not
 * outlive the pose it was set for.
 *
 * Asked only when the answer moves, and only in a shell (`in_app`): a browser
 * tab's window is the browser's to dim, and there is nothing to call there.
 * Kotlin re-applies the last word when an activity is rebuilt, so a rotation
 * does not need a second ask from here.
 */
let lit = null;
function keep_awake(pose) {
	const awake = pose === "screen";
	if (!in_app || awake === lit) return;
	lit = awake;
	screen_awake(awake);
}

/** Apply an app answer (or a browser's word) to the stores. */
function settle(word, pose, touch, device_id = "") {
	const drawn = pose === "screen" ? "screen" : "hand";
	word$.set(WORDS.includes(word) ? word : "auto");
	pose$.set(drawn);
	touch$.set(!!touch);
	device$.set(String(device_id || ""));
	keep_awake(drawn);
}

/**
 * **This device's own word on the wire** (`docs/vidni.md` §1, §7.10): the box
 * keeps one `pose/{device}` row per device, and a browser has no `device.json`
 * to write — so the row is the only box-side home its word has, and a stale
 * row is a word the next load replays (the owner: *"making a browser tab a
 * screen doesn't stick? a reload briefly makes it a screen and then it comes
 * back as a hand"*). **The device is the row's only author**: a hand cannot
 * change *another* device's pose, so a browser speaks for its own row and nothing
 * else (its own settings row is where its own word is chosen, `@stores/pose::turn`).
 * Fire-and-forget: a page with no box behind the wire still keeps the
 * word locally (`keep` above), and a word the box refuses only means the row
 * that stands is the answer.
 */
function say(word) {
	const device = get(device$);
	if (!device) return;
	const act = act_of("pose", { pose: word, at: Date.now(), by: device });
	if (!act) return;
	try {
		send({ resource: CHUNK.pose(device), value: JSON.stringify(act) });
	} catch (e) {
		console.warn("talebox: couldn't send this device's pose word:", e);
	}
}

/**
 * **Read the pose at boot, before the shell draws.** In the app this is one
 * `shell_state` ask — `resolve`'s answer and the hardware that produced it; in
 * a browser it is the word already in `localStorage`. Resolves the pose it
 * settled on.
 */
export async function boot() {
	if (!in_app) {
		const word = held();
		// A browser's name: what the lane set, or a fresh one it keeps. Minted
		// once and stored, so a reload is the same device and a cue addressed
		// to it still arrives.
		const id = held_device() || keep_device(fresh_device());
		settle(word, browser_pose(word), false, id);
	} else {
		const info = await app_info();
		settle(info?.word ?? "auto", info?.pose ?? "hand", info?.touch, info?.device);
	}
	const { get } = await import("svelte/store");
	return get(pose$);
}

/**
 * The settings row's one tap: keep the member's word and apply the answer. In
 * the app that answer comes back from `device_word` (`resolve` read again with
 * this boot's hardware).
 *
 * **In a browser the word is kept *and written to the box*** (`say` above,
 * `docs/vidni.md` §1, §7.10) — the `localStorage` word is the load's answer, and
 * the row is the same word on the wire, so the next load replays what this one
 * chose instead of what the box last heard. Only `word$` moves here: a page
 * that is a screen has no settings row to come back through, so the seam is
 * still the load, and `pose$` stays what this page booted as.
 */
export async function turn(word) {
	const next = WORDS.includes(word) ? word : "auto";
	if (!in_app) {
		keep(next);
		word$.set(next);
		say(next);
		return next;
	}
	const answer = await device_word(next);
	settle(answer?.word ?? next, answer?.pose ?? "hand", answer?.touch, answer?.device ?? get(device$));
	return next;
}
