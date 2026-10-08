/**
 * Compare `timeline-before.json` and `timeline-after.json` for the elements this
 * pass is about — the owner's tail (`hotom_zodan` branch 5) by the box's node
 * key, plus the log's own `scrollHeight` growth after mount.
 *
 * Usage: node compare2.mjs
 */
import { readFileSync } from "node:fs"

const before = JSON.parse(readFileSync("timeline-before.json", "utf8"))
const after = JSON.parse(readFileSync("timeline-after.json", "utf8"))
const near = (a, b, e = 0.75) => Math.abs(a - b) <= e

const NODES = [
	["a single picture", "sohat_mogis_sizud_dukah"],
	["the txt cards", "putup_bohoh_virot_gahur"],
	["three audio strips", "fidim_mubij_laras_zifap"],
	["the photo album (3)", "sukaf_linuh_ratol_tarip"],
	["the video", "junij_vikah_gamoj_luros"],
	["a reply bar", "jubur_zasoj_husil_sodoh"],
	["the 4-square album", "kipab_dogov_nodij_nisim"],
	["the first video", "doloh_vamap_nisoz_titin"],
]

const run_of = (f, arm, view) => f.runs.find((r) => r.arm === arm && r.view.join("x") === view)

function series_of(run) {
	const t0 = run.frames[0].t
	const m = new Map()
	for (const f of run.frames)
		for (const row of f.rows) {
			if (!m.has(row[0])) m.set(row[0], [])
			m.get(row[0]).push([f.t - t0, row[1], row[2], row[3], f.st, row[4]])
		}
	return m
}

function find_article(run, s, node) {
	for (const [id, ser] of s) {
		const x = run.descs[id - 1]
		if (x.tag === "article" && x.node === node) return ser
	}
	return null
}

function moves(ser) {
	const own = []
	const cont = []
	let p = null
	for (const c of ser) {
		if (p) {
			if (!near(p[1], c[1]))
				own.push(`+${Math.round(c[0])}ms ${p[1]}→${c[1]} (${c[1] - p[1] > 0 ? "+" : ""}${(c[1] - p[1]).toFixed(1)})`)
			if (!near(p[3], c[3]))
				cont.push(`+${Math.round(c[0])}ms ${p[3]}→${c[3]} (${c[3] - p[3] > 0 ? "+" : ""}${(c[3] - p[3]).toFixed(1)})`)
		}
		p = c
	}
	return { own, cont, h0: ser[0][1], h1: ser.at(-1)[1], sh0: null }
}

function line(tag, run, s, node) {
	const ser = find_article(run, s, node)
	if (!ser) return `      ${tag.padEnd(6)} (not drawn)`
	const m = moves(ser)
	return `      ${tag.padEnd(6)} h ${m.h0} → ${m.h1} | own: ${m.own.join(", ") || "none"} | above: ${m.cont.join(", ") || "none"}`
}

for (const [arm, view] of [
	["d700", "1280x900"],
	["d700", "412x915"],
	["warm", "1280x900"],
	["warm", "412x915"],
	["known", "1280x900"],
	["known", "412x915"],
]) {
	const b = run_of(before, arm, view)
	const a = run_of(after, arm, view)
	console.log(`\n### ${arm} ${view}`)
	if (!b || !a) {
		console.log("  missing run")
		continue
	}
	const g = (r) => `scrollHeight ${r.frames[0].sh} → ${r.frames.at(-1).sh} (grew ${r.frames.at(-1).sh - r.frames[0].sh}, in ${r.frames.length} frames)`
	console.log(`    log    before: ${g(b)}`)
	console.log(`    log    after : ${g(a)}`)
	const bs = series_of(b)
	const as = series_of(a)
	for (const [label, node] of NODES) {
		console.log(`    ${label}`)
		console.log(line("before", b, bs, node))
		console.log(line("after", a, as, node))
	}
}
