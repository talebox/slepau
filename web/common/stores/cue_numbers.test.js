/**
 * **One spelling for the box's numbers** — every window the box judges a screen
 * with, and the copy of it this page keeps.
 *
 * A browser cannot call into `slepau/chunk` and the box cannot import `web/`, so
 * the windows the page judges with (`web/apps/talebox/cue_age.js`) are *copies*
 * of the ones the box serves with (`slepau/chunk/src/db/cue.rs`). A hand-copied
 * number is one that drifts in silence: `45_000` in one file and `45000` in the
 * other is a screen that is up here and gone there, and no cell goes red. So the
 * **owner is read out of the Rust source** — every `pub const NAME: u64 = …` —
 * and the page's copy is compared with it, naming both files.
 *
 * The pull is by *shape*, not by a list: a window added to the box is a red cell
 * until the page has a copy of it, which is the conversation that should happen
 * anyway ("is this the box's number, or is it the page's own tick?"). The one
 * number that is deliberately the page's — `cue.js::STAGE_LATE_MS`, the grace a
 * row is owed past its beat — is not in the box, so the pull leaves it alone.
 *
 * The parse is `common/utils/rust_source.js`'s (`rust_const`), the same one
 * `apps/talebox/expiry.test.js` reads its four windows with: `2 * 60 * 1000` is
 * arithmetic nobody should hand-simplify, so it is evaluated, never grepped.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { rust_const } from "../utils/rust_source.js"
import * as cue from "../../apps/talebox/cue.js"

const BOX = "slepau/chunk/src/db/cue.rs"
const PAGE = "web/apps/talebox/cue.js"
const AGE = "web/apps/talebox/cue_age.js"
const box = readFileSync(new URL(`../../../${BOX}`, import.meta.url), "utf8")

/** **The windows the box spells** — a `u64` const is a number both sides judge
 *  a screen by; a name of any other type (`POSE_WORDS`, `ERRORS`) is a closed
 *  vocabulary, and `apps/talebox/expiry.test.js` holds those. */
const windows = [...box.matchAll(/^pub const ([A-Z0-9_]+): u64 = /gm)].map((m) => m[1])

test("the box still spells its windows as u64 constants (or this cell watches nothing)", () => {
	assert.ok(windows.length > 0, `no \`pub const …: u64\` read out of ${BOX}`)
	// the four the tree has always copied: a rename here is this cell's subject
	// moving, and the next reader should hear about it from this line
	for (const name of ["STAGE_FRESH_MS", "STAGE_BEAT_MS", "CUE_STALE_MS", "AUTHORITY_MS"])
		assert.ok(windows.includes(name), `${BOX} no longer spells \`${name}\` — the copy this cell guards has no owner`)
})

test("every window the box spells has one copy in the page, and it is the box's number", () => {
	for (const name of windows) {
		assert.equal(
			typeof cue[name],
			"number",
			`${BOX}::${name} has no copy in ${PAGE} — a window the box judges with and the page does not ` +
				`is a screen the two disagree about; add it to ${AGE} and re-export it`,
		)
		const in_box = rust_const(box, name, BOX)
		assert.equal(
			cue[name],
			in_box,
			`${name}: ${PAGE} says ${cue[name]} ms, ${BOX} says ${in_box} ms — one window, one owner`,
		)
	}
})
