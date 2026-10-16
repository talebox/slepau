/**
 * **The bubble's words are the box's own preview, not the markdown.**
 *
 * Android's shade and bubble take a plain `CharSequence` and render no
 * markdown, so a room's sentence is the box's one stripped line — the row's
 * `Summary::last.preview` and, for a fetched tail, each `ViewMessage::preview`
 * (`view::readable_markdown`). The Rust cells on the box side prove a message
 * reaches the view as words (`conversation::view`'s preview cell); this file is
 * the honest app-side half — a **source-shape** cell, because what a phone's
 * SystemUI does with the record cannot be run here — that
 * `src-tauri/src/notify.rs::tail_lines` reads `preview` and keeps the raw
 * `content` only as the fallback for a box too old to carry one.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const NOTIFY = readFileSync(new URL("../src-tauri/src/notify.rs", import.meta.url), "utf8")

/** The body of one `fn name(` in notify.rs, up to the next top-level `fn`. */
function fn_body(name) {
	const start = NOTIFY.indexOf(`fn ${name}(`)
	assert.ok(start >= 0, `${name} is in notify.rs`)
	const rest = NOTIFY.slice(start + 1)
	const cut = rest.search(/\n(pub )?fn /)
	return cut < 0 ? rest : rest.slice(0, cut)
}

test("a tail line reads the box's preview, with content only as a fallback", () => {
	const tail = fn_body("tail_lines")
	const preview = tail.indexOf('.get("preview")')
	const content = tail.indexOf('.get("content")')
	assert.ok(preview >= 0, "tail_lines reads the box's preview")
	assert.ok(content >= 0, "and keeps the raw content as the fallback")
	assert.ok(preview < content, "the preview is read first; content is the fallback")
	// The words the bubble shows are the preview's, not the markdown's: the
	// `let words = …` binding's own first read is `preview`.
	const words = tail.slice(tail.indexOf("let words"), tail.indexOf("let file"))
	assert.match(
		words,
		/let words = message\s*\.get\("preview"\)/,
		"the line's words are the box's preview",
	)
})

test("a line learns whose words they are from the transcript's own role", () => {
	// `notify::Bubble::by_box` is the core's own judgement and never a second
	// rule (`ViewMessage::role`, `ViewRole::Assistant`): it is what makes the
	// box's own line wear her lyre and not the disc of her name (`notify::marks`,
	// `marks::worn`), and a box too old to carry a role reads as a person.
	const tail = fn_body("tail_lines")
	assert.match(
		tail,
		/let by_box =\s*message\s*\.get\("role"\)/,
		"the line's box-ness is the box's own word",
	)
})
