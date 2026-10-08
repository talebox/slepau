/**
 * Compare `timeline-before.json` and `timeline-after.json` for the elements the
 * report names — by the box's node key, and by the record a src names.
 *
 * For each: the height it is born at and the height it settles at, its own
 * post-mount height changes, what moved it in the content (`contentTop`, i.e. a
 * box above grew), and the log's own `scrollHeight` growth after mount.
 *
 * Usage: node compare.mjs
 */
import { readFileSync } from "node:fs"

const before = JSON.parse(readFileSync("timeline-before.json", "utf8"))
const after = JSON.parse(readFileSync("timeline-after.json", "utf8"))
const near = (a, b, e = 0.75) => Math.abs(a - b) <= e

/** Rows named in the report: an `article.msg` by the box's node key. */
const NODES = [
	["single band picture", "sohat_mogis_sizud_dukah"],
	["collage (4 pictures)", "kipab_dogov_nodij_nisim"],
	["video", "doloh_vamap_nisoz_titin"],
	["route-A chart /tavla/charts/dikof_navok.svg", "sozup_damov_buloh_pafid"],
	["record chart /kurji/hofos_vodit_fahol_zalat", "sohib_gotak_sozum_vipov"],
	["duck markdown picture", "zuvur_kinad_fohov_balut"],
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

function find_src(run, s, needle) {
	for (const [id, ser] of s) {
		const x = run.descs[id - 1]
		if ((x.tag === "img" || x.tag === "svg") && x.src.includes(needle)) return { x, ser }
	}
	return null
}

/** The own-height changes and the content moves of a series. */
function moves(ser) {
	const own = []
	const cont = []
	let p = null
	for (const c of ser) {
		if (p) {
			if (!near(p[1], c[1])) {
				const d = c[1] - p[1]
				own.push(`+${Math.round(c[0])}ms ${p[1]}→${c[1]} (${d > 0 ? "+" : ""}${d.toFixed(1)})`)
			}
			if (!near(p[3], c[3])) {
				const d = c[3] - p[3]
				cont.push(`+${Math.round(c[0])}ms contentTop ${p[3]}→${c[3]} (${d > 0 ? "+" : ""}${d.toFixed(1)})`)
			}
		}
		p = c
	}
	return { own, cont, h0: ser[0][1], h1: ser.at(-1)[1] }
}

function line(tag, run, s, node) {
	const ser = find_article(run, s, node)
	if (!ser) return `  ${tag.padEnd(6)} (article not found)`
	const m = moves(ser)
	return `  ${tag.padEnd(6)} article ${m.h0} → ${m.h1} | own: ${m.own.join(", ") || "none"} | above: ${m.cont.join(", ") || "none"}`
}

for (const [arm, view] of [
	["d700", "1280x1600"],
	["d700", "1280x900"],
	["d700", "412x915"],
	["warm", "1280x1600"],
	["warm", "1280x900"],
	["warm", "412x915"],
	["failonce", "1280x1600"],
]) {
	const b = run_of(before, arm, view)
	const a = run_of(after, arm, view)
	console.log(`\n### ${arm} ${view}`)
	if (!b || !a) {
		console.log("  missing run")
		continue
	}
	console.log(
		`  log    before: scrollHeight ${b.frames[0].sh} → ${b.frames.at(-1).sh} (grew ${b.frames.at(-1).sh - b.frames[0].sh})`
	)
	console.log(
		`  log    after : scrollHeight ${a.frames[0].sh} → ${a.frames.at(-1).sh} (grew ${a.frames.at(-1).sh - a.frames[0].sh})`
	)
	const bs = series_of(b)
	const as = series_of(a)
	for (const [label, node] of NODES) {
		console.log(`  ${label}`)
		console.log(line("before", b, bs, node))
		console.log(line("after", a, as, node))
	}
}
