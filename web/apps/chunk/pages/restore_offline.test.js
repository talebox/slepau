/**
 * **Offline, a restore is a real refusal — and the wire's words are not a
 * sentence for a person.**
 *
 * Both restore doors (`Trash.svelte`'s Restore, `History.svelte`'s "Restore
 * this") are POSTs the box has to take; there is no journal for them, so with
 * no box they fail at once with the core's fabricated 503
 * (`@utils/network`'s `is_offline`). The pages used to interpolate `${e}` —
 * `503 Couldn't reach your family's boxes: …` — a status code and a log line,
 * not the fact. Offline they now say the one thing that is true and names the
 * box; a real refusal (404, 403) keeps the box's own reason.
 *
 * `docs/offline.md`: no raw status code reaches a person.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const trash = readFileSync(new URL("./Trash.svelte", import.meta.url), "utf8")
const history = readFileSync(new URL("./History.svelte", import.meta.url), "utf8")

test("the trash's restore names the box offline, not the status", () => {
	assert.match(
		trash,
		/import \{ is_offline \} from "@utils\/network"/,
		"the one marker for the core's 503"
	)
	assert.match(
		trash,
		/is_offline\(e\)\s*\?\s*`Couldn't bring back \$\{name_of\(row\)\} — the box isn't here\.`\s*:\s*`Couldn't bring back \$\{name_of\(row\)\} — \$\{e\}`/,
		"offline names the note and the box; a service's answer keeps its reason"
	)
})

test("the history's restore names the box offline, not the status", () => {
	assert.match(
		history,
		/is_offline\(e\)\s*\?\s*"Couldn't restore — the box isn't here\."\s*:\s*`Couldn't restore — \$\{e\}`/,
		"offline is one sentence; a real refusal still says why"
	)
})
