/**
 * **The shape a chart's own bytes declare** (`lib/chart_shape.js`): the one
 * witness a box can reserve a chart from before `lib/inline_charts.js` swaps
 * the `<img>` for the `<svg>`. Its root says its own shape — `viewBox` or
 * numeric `width`/`height` — and anything else is no shape at all: a chart
 * nobody can read reserves nothing, because a guessed ratio is a different
 * jump.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { shape_of_svg } from "./lib/chart_shape.js"

test("a chart's viewBox is its shape", () => {
	// The real one (`/tavla/charts/dikof_navok.svg`): both spellings agree.
	assert.deepEqual(
		shape_of_svg('<svg width="800" height="480" viewBox="0 0 800 480" xmlns="x">'),
		{ w: 800, h: 480 }
	)
	// The `viewBox` is preferred where the two disagree: it is the ratio a
	// browser draws, and `width`/`height` are only its default size.
	assert.deepEqual(shape_of_svg('<svg width="10" height="10" viewBox="0 0 800 480">'), {
		w: 800,
		h: 480,
	})
	// A pretty-printed root and a comma-separated box are the same shape.
	assert.deepEqual(
		shape_of_svg('<svg\n  viewBox="0,0,300.5,100"\n  xmlns="x">\n</svg>'),
		{ w: 300.5, h: 100 }
	)
	// With no `viewBox`, numeric sides are the shape — `px` and all.
	assert.deepEqual(shape_of_svg('<svg width="640px" height="360px">'), { w: 640, h: 360 })
})

test("no shape nobody can read — never a guessed ratio", () => {
	assert.equal(shape_of_svg(""), null)
	assert.equal(shape_of_svg("<div>not a chart</div>"), null)
	// A percentage is a promise to whoever lays it out, not a shape.
	assert.equal(shape_of_svg('<svg width="100%" height="100%">'), null)
	assert.equal(shape_of_svg('<svg width="20em" height="10em">'), null)
	// A half reading, a zero or negative side, a junk box: nothing.
	assert.equal(shape_of_svg('<svg width="800">'), null)
	assert.equal(shape_of_svg('<svg viewBox="0 0 0 480">'), null)
	assert.equal(shape_of_svg('<svg viewBox="0 0 800 -480">'), null)
	assert.equal(shape_of_svg('<svg viewBox="nope">'), null)
	// `stroke-width` is not `width`: the name is read at an attribute boundary.
	assert.equal(shape_of_svg('<svg stroke-width="2" viewBox="nope">'), null)
})
