/**
 * The measured shift, row by row: for each run, every `article.msg` whose own
 * height changed after mount, with the moment (`dt`, ms) and the delta — the
 * log's own scrollHeight timeline is printed above them.
 *
 * Usage: node shifts.mjs timeline-before.json timeline-after.json [arm]
 */
import { readFileSync } from "node:fs"

const [before_f, after_f, only] = process.argv.slice(2)
const near = (a, b, e = 0.75) => Math.abs(a - b) <= e

function rows(run) {
	const t0 = run.frames[0].t
	const by = new Map()
	for (const f of run.frames)
		for (const r of f.rows) {
			if (!by.has(r[0])) by.set(r[0], [])
			by.get(r[0]).push([f.t - t0, r[1]])
		}
	const out = []
	for (const [id, s] of by) {
		const x = run.descs[id - 1]
		if (x.tag !== "article") continue
		const ev = []
		let p = null
		for (const c of s) {
			if (p && !near(p[1], c[1])) ev.push([Math.round(c[0]), +(c[1] - p[1]).toFixed(1)])
			p = c
		}
		if (ev.length) out.push(`${x.cls.replace(/svelte-\S+/g, "").trim()} [${x.node}]  ${ev.map(([t, d]) => `+${t}ms ${d > 0 ? "+" : ""}${d}`).join("  ")}`)
	}
	const sh = run.frames.map((f, i) => (i ? `${Math.round(f.t - t0)}:${f.sh}` : null)).filter(Boolean)
	return { sh: sh.join(" "), rows: out }
}

for (const f of [before_f, after_f]) {
	const d = JSON.parse(readFileSync(f, "utf8"))
	console.log(`\n========== ${f} (${d.commit?.slice(0, 8) ?? "?"}) ==========`)
	for (const run of d.runs) {
		if (only && run.arm !== only && run.view.join("x") !== only) continue
		const r = rows(run)
		console.log(`\n-- ${run.arm} ${run.view.join("x")} (bytes +${run.delay}ms) --`)
		console.log(`   scrollHeight: ${r.sh}`)
		for (const line of r.rows) console.log(`   ${line}`)
	}
}
