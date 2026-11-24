/**
 * **The room's sources, in one text** — the store every surface imports
 * (`./screens.js`) is a façade over three modules (`./hand.js`, the hand's hold
 * on the room; `./screen.js`, the room's row performed; `./lists.js`, the list
 * behind a bed), and several cells keep a rule that lives in one of them by
 * reading the source, because the rule has no unit-test host of its own (the
 * seam `press` is, the shape `echo` writes, the tick a claim keeps).
 *
 * Those cells ask for "the store" and mean all of it, so this is the one
 * spelling of that read: the façade first, then the three modules in the order
 * the docs speak in — so an `indexOf` comparison between two facts that share
 * one module keeps the meaning the source itself has.
 */
import { readFileSync } from "node:fs"

/** The store's four files as one text, comments and all. */
export const room_source = () =>
	["screens.js", "hand.js", "screen.js", "lists.js"]
		.map((one) => readFileSync(new URL(`./${one}`, import.meta.url), "utf8"))
		.join("\n")
