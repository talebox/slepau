/**
 * Read a `timeline-<pass>.json` and print, for each element that moved, the
 * movement events as measured:
 *
 *   row = [elementId, height, viewportTop, contentTop, clampH]
 *
 * `contentTop` = rect.top - log.top + scrollTop — the element's place in the
 * log's *content*, scroll-invariant. So a change in `dcontent` is "a box above
 * grew" (or the element itself moved in the flow), `dh` is the element's own
 * height change, and `dscroll` is the view moving.
 *
 * Usage: node analyze.mjs timeline-before.json [arm|WxH]
 */
import { readFileSync } from "node:fs"

const file = process.argv[2] ?? "timeline-before.json"
const which = process.argv[3]
const d = JSON.parse(readFileSync(file, "utf8"))
const near = (a, b, eps = 0.75) => Math.abs(a - b) <= eps

function name_of(x, i) {
	const bits = [x.tag]
	if (x.cls)
		bits.push(
			"." +
				x.cls
					.split(/\s+/)
					.filter((c) => c && !c.startsWith("svelte-"))
					.join(".")
		)
	if (x.node) bits.push("[" + x.node.slice(0, 10) + "]")
	if (x.src) bits.push("(" + x.src.slice(-30) + ")")
	return `#${i + 1} ${bits.join(" ")}`
}

function analyze_run(run) {
	const L = []
	const t0 = run.frames[0].t
	L.push(
		`\n=== arm=${run.arm} (delay ${run.delay}ms${run.warm ? ", warm sizes" : ""}) view=${run.view.join("x")} frames=${run.frames.length} ===`
	)
	L.push("frames: dt | scrollTop | scrollHeight | clientHeight")
	for (const f of run.frames)
		L.push(
			`   ${String(Math.round(f.t - t0)).padStart(5)}  st ${String(f.st).padStart(5)}  sh ${String(
				f.sh
			).padStart(5)}  ch ${f.ch}`
		)

	const series = new Map()
	for (const f of run.frames)
		for (const row of f.rows) {
			if (!series.has(row[0])) series.set(row[0], [])
			series.get(row[0]).push([f.t - t0, row[1], row[2], row[3], f.st, row[4]])
		}

	const moved = []
	for (const [id, s] of series) {
		const events = []
		let prev = null
		for (const c of s) {
			if (prev && (!near(prev[1], c[1]) || !near(prev[3], c[3]))) {
				events.push({
					dt: c[0],
					dh: c[1] - prev[1],
					h: prev[1],
					h2: c[1],
					dcontent: c[3] - prev[3],
					dscroll: c[4] - prev[4],
					clampH: c[5],
				})
			}
			prev = c
		}
		if (events.length) moved.push({ id, x: run.descs[id - 1], first: s[0], last: s.at(-1), events })
	}
	moved.sort((a, b) => a.events[0].dt - b.events[0].dt)
	for (const m of moved) {
		L.push(`\n${name_of(m.x, m.id - 1)}   h ${m.first[1]} → ${m.last[1]}   contentTop ${m.first[3]} → ${m.last[3]}`)
		for (const e of m.events) {
			const parts = []
			if (!near(e.dh, 0)) parts.push(`its own height ${e.dh > 0 ? "+" : ""}${e.dh.toFixed(1)}px`)
			if (!near(e.dcontent, 0))
				parts.push(`a box above it grew ${e.dcontent > 0 ? "+" : ""}${e.dcontent.toFixed(1)}px`)
			parts.push(`scrollTop ${e.dscroll >= 0 ? "+" : ""}${e.dscroll.toFixed(1)}`)
			L.push(`   dt ${String(Math.round(e.dt)).padStart(5)}ms  h ${e.h}→${e.h2}  :: ${parts.join(" ; ")}`)
		}
	}
	return L.join("\n")
}

const runs = which
	? d.runs.filter((r) => String(r.view.join("x")) === which || r.arm === which)
	: d.runs
for (const run of runs) console.log(analyze_run(run))
