/**
 * **The message card** (`InlineMessage.svelte`) and the seam's dispatcher
 * (`Inline.svelte`): a `/x/{key}` standing inside another record wears the
 * reply bar's own words and shape — the reply feature's *reference, never a
 * copy* — through the same `@comps/Resolve.svelte` every kind uses. The
 * registry pairs the kind with the seam's `Inline` (`resolve.test.js`'s own
 * drift guard); this holds the words and the shape.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

const read = (name) => readFileSync(new URL(name, import.meta.url), "utf8")
const card = read("./InlineMessage.svelte")
const inline = read("./Inline.svelte")
const island = read("./island.js")
const registry = readFileSync(new URL("../../common/stores/registry.js", import.meta.url), "utf8")

test("the message card wears the reply bar's own words", () => {
	// The rule, once: the box's `ReplyView` through `reply_said`, the same call
	// the bar makes — never a second reading of the fields.
	assert.match(card, /import \{ reply_said \} from "\.\/lib\/reply\.js"/)
	assert.match(
		card,
		/\$: said = view && !view\.gone \? reply_said\(view, \{ assistant_name: \$assistant_name \}\) : null/,
		"the box's own view, resolved by the bar's rule"
	)
	// The bar's own parts: the author's mark and name, and one clamped line.
	assert.match(card, /<LyraMark size=\{13\} \/>/, "the box's own mark")
	assert.match(
		card,
		/<UserImg size=\{13\} user=\{face\.user\} photo=\{face\.photo\} \/>/,
		"a person's disc"
	)
	assert.match(card, /<span>\{said\.author\}<\/span>/, "the author's name")
	assert.match(card, /<span class="preview">\{said\.preview\}<\/span>/, "one line of the target")
	assert.match(card, /text-overflow: ellipsis/, "and the drawing clamps where the bar does")
	// The words come from the box's own ask, and nothing else.
	assert.match(card, /import \{ assistant_name, node_view, people\$ \} from "\.\/store\.js"/)
	assert.match(card, /node_view\(id\)\.then\(/, "one ask")
})

test("a key nobody owns says nothing, and the resolution falls back to the link", () => {
	// The seam's existing rule: a gone key — or one with no author at all — is
	// nobody's card, so `fallback` lets the plain `/x/{key}` link stand; a live
	// one is the card.
	assert.match(card, /dispatch\("fallback"\)/, "a gone key is the plain link")
	assert.match(card, /dispatch\("ready"\)/, "a live one is the card")
	assert.match(card, /\{#if said\}/, "nothing is drawn until the box answers")
})

test("the id's shape picks the record, and the seam forwards the verdict", () => {
	assert.match(inline, /import InlineChat from "\.\/InlineChat\.svelte"/)
	assert.match(inline, /import InlineMessage from "\.\/InlineMessage\.svelte"/)
	assert.match(
		inline,
		/\$: message = \(id \?\? ""\)\.split\("_"\)\.length === 4/,
		"four words is a message key"
	)
	assert.match(
		inline,
		/<InlineMessage \{id\} \{caption\} on:ready on:fallback \/>/,
		"a message card, forwarding"
	)
	assert.match(
		inline,
		/<InlineChat \{id\} \{text\} \{caption\} on:ready on:fallback \/>/,
		"a chat card"
	)
	// The seam exports it as `Inline`, and the registry pairs tavla with both
	// kinds (the drift guard in `resolve.test.js` cells the pairing).
	assert.match(island, /export \{ default as Inline \} from "\.\/Inline\.svelte"/)
	assert.match(registry, /name: "tavla",[\s\S]*?inline: \["conversation", "message"\]/)
})

test("the card still compiles with no warnings", () => {
	for (const [name, text] of [
		["InlineMessage.svelte", card],
		["Inline.svelte", inline],
	]) {
		const { warnings } = compile(text, { generate: "dom", filename: name })
		assert.deepEqual(warnings.map((w) => `${w.code}: ${w.message}`), [], name)
	}
})
