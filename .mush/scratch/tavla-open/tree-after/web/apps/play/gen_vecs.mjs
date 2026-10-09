/**
 * gen_vecs.mjs — bakes `vecs.json`: one real sentence embedding per term the
 * playground corpus can say, plus the ten hue-bearing anchors.
 *
 * Offline, on purpose. The browser never runs a model — in the real system a
 * box embeds at ingest and the client only receives vectors — and the anchors
 * must be *stable*: they carry hues, and a hue that moved when the corpus size
 * knob went from 8,000 to 30,000 would break the whole design. So they are
 * clustered once, here, over the 8,000-item corpus, and nothing recomputes
 * them at runtime.
 *
 * ── Running it ──────────────────────────────────────────────────────────
 *
 * Lives here, runs from a scratch dir, so Node resolves `node_modules` there
 * and Parcel never sees a stray one inside an app folder:
 *
 *     mkdir -p .tmp/embed && cd .tmp/embed && npm init -y
 *     npm i @huggingface/transformers
 *     cp ../../web/apps/play/gen_vecs.mjs . && node gen_vecs.mjs
 *
 * The model cache lands in `.tmp/embed/.model_cache`, so a re-run is cheap.
 * Nothing in `web/package.json` depends on any of this — which is also why
 * Node prints one `MODULE_TYPELESS_PACKAGE_JSON` warning for `corpus.js`:
 * that package.json has no `type` field and is not this script's to change.
 * Harmless.
 *
 * ── Two passes ──────────────────────────────────────────────────────────
 *
 * The anchors need item vectors and the item vectors need the term table, so:
 *
 * 1. Walk every item's `fields_of` (imported from `vectors.js` — the single
 *    source of truth for *what* an item says), collect the distinct terms,
 *    embed each one's readable form with `Xenova/all-MiniLM-L6-v2`
 *    (feature-extraction, mean-pooled, normalised, 384-d), PCA to 64, write.
 * 2. Load that table, take every item's vector through `make_vectors`,
 *    k-means k=10, name each cluster from its three nearest terms, order the
 *    ten along PCA-1 of their centres and spread hues from 20° in 36° steps —
 *    so neighbours in meaning are neighbours on the wheel. Write again.
 *
 * `vectors.js` imports its table the way Parcel wants it — a plain
 * `import table from "./vecs.json"`. Node needs `with { type: "json" }` for
 * that, which Parcel has no opinion about, so rather than bend the shipped
 * module to suit the generator, the generator serves the JSON itself through
 * a loader hook. The nonce is what lets pass 2 see the table pass 1 wrote.
 */

import { readFileSync, writeFileSync, statSync } from "node:fs"
import { registerHooks } from "node:module"
import { pipeline, env } from "@huggingface/transformers"

const CORPUS = "../../web/apps/play/corpus.js"
const VECTORS = "../../web/apps/play/vectors.js"
const OUT = "../../web/apps/play/vecs.json"

const MODEL = "Xenova/all-MiniLM-L6-v2"
const DIMS = 64
const SIZE = 8000
const K = 10
const HUE_0 = 20

env.cacheDir = "./.model_cache"

// ── serving `vecs.json` to Node ─────────────────────────────────────────

/** What the hook answers with, and the nonce that busts the module cache. */
let TABLE = { dims: DIMS, model: MODEL, terms: {}, anchors: [] }
let gen = 0

registerHooks({
	resolve(spec, ctx, next) {
		// Short-circuited, not deferred: the default resolver wants the file to
		// exist, and on a fresh clone it does not yet.
		if (spec.endsWith("vecs.json"))
			return {
				url: `${new URL(spec, ctx.parentURL)}?g=${gen}`,
				format: "module",
				shortCircuit: true,
			}
		return next(spec, ctx)
	},
	load(url, ctx, next) {
		if (url.includes("vecs.json"))
			return {
				format: "module",
				shortCircuit: true,
				source: `export default ${JSON.stringify(TABLE)}`,
			}
		return next(url, ctx)
	},
})

/** A fresh `vectors.js`, bound to `table`. */
const load_vectors = (table) => {
	TABLE = table
	gen++
	return import(`${VECTORS}?g=${gen}`)
}

// ── readable forms ──────────────────────────────────────────────────────

/**
 * Which field's transform wins when a term wears several — `camera` is both a
 * rule label and a folder name.
 */
const FIELD_RANK = ["word", "person", "rule", "kind", "tag", "caption", "seen", "folder", "when", "ext"]

/**
 * What actually goes to the model. The table is keyed by the *raw* term; only
 * the string we embed is dressed up, because a slug is not a sentence:
 *
 * - `finances/receipts` → `finances receipts`, `backup-2016` → `backup 2016`.
 *   A namespace separator is a word boundary, nothing more.
 * - `jpg` → `a .jpg image file`. `jpg` alone means nothing to MiniLM; the
 *   kind comes from the corpus itself (`rules::kind_from_name`'s table), so
 *   `rs` reads as source code and `flac` as audio. Every extension lanli
 *   can't type is downloaded software here (`deb`, `exe`, `appimage`,
 *   `tar.gz`) — those get `installer package`.
 * - `1990s` → `from the 1990s`, `1996` → `from 1996`. A bare year is a
 *   number; a dated phrase is a memory.
 * - `code` → `source code`, because a bare `code` is a passcode as easily as
 *   a repository, and `other` → said out loud, since the word is a pronoun.
 *   Each kind is embedded as the thing lanli means by it.
 * - Captions, tags, told names, events and OCR go through untouched. They are
 *   already English.
 */
const EXT_PHRASE = {
	image: "image file",
	video: "video file",
	audio: "audio file",
	document: "document file",
	text: "plain text file",
	archive: "archive file",
	code: "source code file",
	other: "installer package",
}

const KIND_PHRASE = {
	image: "an image",
	video: "a video",
	audio: "audio",
	document: "a document",
	text: "plain text",
	archive: "an archive",
	code: "source code",
	other: "a file of an unknown kind",
}

const spaced = (t) => t.replace(/[/\-_]+/g, " ").replace(/\s+/g, " ").trim()

function readable(term, field, ext_kind) {
	if (field === "ext")
		return `a .${term} ${EXT_PHRASE[ext_kind.get(term) || "other"] || "file"}`
	if (field === "kind") return KIND_PHRASE[term] || term
	if (field === "when") {
		if (/^\d{4}s$/.test(term)) return `from the ${term}`
		if (/^\d{4}$/.test(term)) return `from ${term}`
		return term
	}
	if (field === "word" || field === "folder") return spaced(term)
	return term
}

// ── linear algebra, just enough of it ───────────────────────────────────

/** mulberry32, so every restart and every re-run draws the same numbers. */
function prng(seed) {
	let a = seed >>> 0
	return () => {
		a = (a + 0x6d2b79f5) >>> 0
		let t = a
		t = Math.imul(t ^ (t >>> 15), t | 1)
		t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
		return ((t ^ (t >>> 14)) >>> 0) / 4294967296
	}
}

/**
 * Cyclic Jacobi on a symmetric `n`×`n` matrix, in place. Returns the
 * eigenvector matrix (columns); eigenvalues land on `A`'s diagonal. Slow and
 * exact, which is the right trade for a generator that runs once.
 */
function jacobi(A, n, sweeps = 40) {
	const V = new Float64Array(n * n)
	for (let i = 0; i < n; i++) V[i * n + i] = 1
	for (let s = 0; s < sweeps; s++) {
		let off = 0
		for (let p = 0; p < n; p++)
			for (let q = p + 1; q < n; q++) off += A[p * n + q] * A[p * n + q]
		if (off < 1e-20) break
		// Numerical Recipes' early-sweep threshold: skip the small pairs while
		// the big ones are still moving.
		const tresh = s < 4 ? (0.2 * Math.sqrt(off)) / (n * n) : 0
		for (let p = 0; p < n; p++) {
			for (let q = p + 1; q < n; q++) {
				const apq = A[p * n + q]
				if (Math.abs(apq) <= tresh || Math.abs(apq) < 1e-300) continue
				const theta = (A[q * n + q] - A[p * n + p]) / (2 * apq)
				const t =
					(theta >= 0 ? 1 : -1) / (Math.abs(theta) + Math.sqrt(theta * theta + 1))
				const c = 1 / Math.sqrt(t * t + 1)
				const sn = t * c
				for (let i = 0; i < n; i++) {
					const aip = A[i * n + p],
						aiq = A[i * n + q]
					A[i * n + p] = c * aip - sn * aiq
					A[i * n + q] = sn * aip + c * aiq
				}
				for (let i = 0; i < n; i++) {
					const api = A[p * n + i],
						aqi = A[q * n + i]
					A[p * n + i] = c * api - sn * aqi
					A[q * n + i] = sn * api + c * aqi
				}
				for (let i = 0; i < n; i++) {
					const vip = V[i * n + p],
						viq = V[i * n + q]
					V[i * n + p] = c * vip - sn * viq
					V[i * n + q] = sn * vip + c * viq
				}
			}
		}
	}
	return V
}

/**
 * PCA over `rows` (each the same length), keeping `k` components. Each
 * component's largest coordinate is forced positive, so a re-run cannot flip
 * a sign and rotate every hue.
 */
function pca(rows, k) {
	const n = rows.length
	const d = rows[0].length
	const mean = new Float64Array(d)
	for (const r of rows) for (let j = 0; j < d; j++) mean[j] += r[j]
	for (let j = 0; j < d; j++) mean[j] /= n
	const X = new Float64Array(n * d)
	for (let i = 0; i < n; i++)
		for (let j = 0; j < d; j++) X[i * d + j] = rows[i][j] - mean[j]
	const C = new Float64Array(d * d)
	for (let i = 0; i < n; i++) {
		const off = i * d
		for (let a = 0; a < d; a++) {
			const xa = X[off + a]
			if (!xa) continue
			for (let b = a; b < d; b++) C[a * d + b] += xa * X[off + b]
		}
	}
	for (let a = 0; a < d; a++) for (let b = a + 1; b < d; b++) C[b * d + a] = C[a * d + b]
	const V = jacobi(C, d)
	const order = []
	for (let j = 0; j < d; j++) order.push([C[j * d + j], j])
	order.sort((a, b) => b[0] - a[0])
	const total = order.reduce((acc, o) => acc + Math.max(0, o[0]), 0) || 1
	let kept = 0
	const comps = []
	for (let c = 0; c < Math.min(k, d); c++) {
		const [lam, j] = order[c]
		kept += Math.max(0, lam)
		const v = new Float64Array(d)
		for (let i = 0; i < d; i++) v[i] = V[i * d + j]
		let big = 0
		for (let i = 1; i < d; i++) if (Math.abs(v[i]) > Math.abs(v[big])) big = i
		if (v[big] < 0) for (let i = 0; i < d; i++) v[i] = -v[i]
		comps.push(v)
	}
	const project = (x) => {
		const y = new Float64Array(comps.length)
		for (let c = 0; c < comps.length; c++) {
			let s = 0
			for (let i = 0; i < d; i++) s += (x[i] - mean[i]) * comps[c][i]
			y[c] = s
		}
		return y
	}
	return { project, kept: kept / total }
}

const dot = (a, b) => {
	let s = 0
	for (let i = 0; i < a.length; i++) s += a[i] * b[i]
	return s
}

const unit = (v) => {
	const n = Math.sqrt(dot(v, v))
	if (n) for (let i = 0; i < v.length; i++) v[i] /= n
	return v
}

/**
 * Spherical k-means over unit vectors: closeness is the dot product, and a
 * centroid is its members' mean, re-normalised. k-means++ seeding, a handful
 * of seeded restarts, best inertia wins.
 *
 * `w[i]` is how many items say `vecs[i]` — thousands of them say the same
 * handful of things, so identical vectors are collapsed and carried as
 * weights. Weighted like this it is exactly k-means over all 8,000 items,
 * only cheaper: the anchors follow where the *items* are, not where the
 * vocabulary is.
 */
function kmeans(vecs, w, k, seed = 7, restarts = 6, iters = 60) {
	const d = vecs[0].length
	const gap2 = (i, nearest) => w[i] * Math.max(1e-9, (1 - nearest[i]) ** 2)
	let best = null
	for (let r = 0; r < restarts; r++) {
		const rand = prng(seed + r * 1013)
		// k-means++ : one at random, then far from what is already picked
		const total_w = w.reduce((a, b) => a + b, 0)
		let x0 = rand() * total_w
		let first = 0
		for (let i = 0; i < vecs.length; i++) {
			x0 -= w[i]
			if (x0 <= 0) {
				first = i
				break
			}
		}
		const cents = [Float64Array.from(vecs[first])]
		const nearest = new Float64Array(vecs.length).fill(-1)
		while (cents.length < k) {
			let total = 0
			const c = cents[cents.length - 1]
			for (let i = 0; i < vecs.length; i++) {
				const s = dot(vecs[i], c)
				if (s > nearest[i]) nearest[i] = s
				total += gap2(i, nearest)
			}
			let x = rand() * total
			let pick = vecs.length - 1
			for (let i = 0; i < vecs.length; i++) {
				x -= gap2(i, nearest)
				if (x <= 0) {
					pick = i
					break
				}
			}
			cents.push(Float64Array.from(vecs[pick]))
		}
		const of = new Int32Array(vecs.length).fill(-1)
		let inertia = 0
		for (let t = 0; t < iters; t++) {
			let moved = 0
			inertia = 0
			for (let i = 0; i < vecs.length; i++) {
				let bi = 0,
					bs = -Infinity
				for (let c = 0; c < k; c++) {
					const s = dot(vecs[i], cents[c])
					if (s > bs) {
						bs = s
						bi = c
					}
				}
				inertia += w[i] * bs
				if (of[i] !== bi) {
					of[i] = bi
					moved++
				}
			}
			if (!moved && t) break
			const sums = []
			const counts = new Float64Array(k)
			for (let c = 0; c < k; c++) sums.push(new Float64Array(d))
			for (let i = 0; i < vecs.length; i++) {
				const s = sums[of[i]]
				counts[of[i]] += w[i]
				for (let j = 0; j < d; j++) s[j] += w[i] * vecs[i][j]
			}
			for (let c = 0; c < k; c++) {
				if (!counts[c]) continue
				cents[c] = unit(sums[c])
			}
		}
		if (!best || inertia > best.inertia) best = { cents, of: Int32Array.from(of), inertia }
	}
	return best
}

// ── writing it out ──────────────────────────────────────────────────────

/** 4 decimals, so the file stays diff-able. `-0` is not a number anybody needs. */
const r4 = (x) => {
	const v = Math.round(x * 1e4) / 1e4
	return v === 0 ? 0 : v
}

const vec_json = (v) => "[" + Array.from(v, r4).join(", ") + "]"

function write_table(table) {
	const lines = []
	lines.push("{")
	lines.push(`\t"dims": ${table.dims},`)
	lines.push(`\t"model": ${JSON.stringify(table.model)},`)
	lines.push('\t"terms": {')
	const keys = Object.keys(table.terms).sort()
	keys.forEach((t, i) => {
		lines.push(`\t\t${JSON.stringify(t)}: ${vec_json(table.terms[t])}${i < keys.length - 1 ? "," : ""}`)
	})
	lines.push("\t},")
	lines.push('\t"anchors": [')
	table.anchors.forEach((a, i) => {
		lines.push("\t\t{")
		lines.push(`\t\t\t"key": ${JSON.stringify(a.key)},`)
		lines.push(`\t\t\t"name": ${JSON.stringify(a.name)},`)
		lines.push(`\t\t\t"hue": ${a.hue},`)
		lines.push(`\t\t\t"terms": ${JSON.stringify(a.terms)},`)
		lines.push(`\t\t\t"center": ${vec_json(a.center)}`)
		lines.push(`\t\t}${i < table.anchors.length - 1 ? "," : ""}`)
	})
	lines.push("\t]")
	lines.push("}")
	writeFileSync(OUT, lines.join("\n") + "\n")
	// Read it back, so what the next pass sees is what the browser will see —
	// rounding included.
	return JSON.parse(readFileSync(OUT, "utf8"))
}

// ── pass 1: the term table ──────────────────────────────────────────────

const t0 = Date.now()
const { make_corpus } = await import(CORPUS)
const corpus = make_corpus(SIZE)
console.log(`corpus: ${corpus.items.length} items, ${corpus.places.length} places`)

const { fields_of } = await load_vectors(TABLE)

/** term → the fields it was seen under, and the ext → kind table. */
const fields = new Map()
const ext_kind = new Map()
for (const it of corpus.items) {
	if (it.ext) ext_kind.set(it.ext, it.kind)
	for (const [term, , field] of fields_of(it)) {
		let f = fields.get(term)
		if (!f) fields.set(term, (f = new Set()))
		f.add(field)
	}
}

const terms = [...fields.keys()].sort()
const field_of = new Map()
for (const t of terms) {
	const seen = fields.get(t)
	field_of.set(t, FIELD_RANK.find((f) => seen.has(f)) || "word")
}
const by_field = {}
for (const t of terms) by_field[field_of.get(t)] = (by_field[field_of.get(t)] || 0) + 1
console.log(`terms: ${terms.length}`, by_field)

const phrases = terms.map((t) => readable(t, field_of.get(t), ext_kind))
console.log(`embedding ${phrases.length} phrases with ${MODEL}…`)
const fe = await pipeline("feature-extraction", MODEL)
const raw = []
for (let i = 0; i < phrases.length; i += 32) {
	const batch = phrases.slice(i, i + 32)
	const out = await fe(batch, { pooling: "mean", normalize: true })
	const [rows, wide] = out.dims
	for (let r = 0; r < rows; r++) raw.push(out.data.slice(r * wide + 0, r * wide + wide))
}
console.log(`embedded: ${raw.length} × ${raw[0].length}`)

const term_pca = pca(raw, DIMS)
console.log(`pca ${raw[0].length} → ${DIMS}: ${(term_pca.kept * 100).toFixed(1)}% of variance kept`)

const term_rows = {}
terms.forEach((t, i) => {
	term_rows[t] = unit(term_pca.project(raw[i]))
})

TABLE = write_table({ dims: DIMS, model: MODEL, terms: term_rows, anchors: [] })
console.log(`wrote ${OUT} (terms only)`)

// ── pass 2: the anchors ─────────────────────────────────────────────────

const V = await load_vectors(TABLE)
const { make_vectors, near } = V
const vectors = make_vectors(corpus.items)

// One vector per *distinct* item vector — thousands of items say the same
// handful of things, and k-means should not be paid per duplicate.
const seen = new Map()
for (const it of corpus.items) {
	const v = vectors.vec_of(it)
	if (!dot(v, v)) continue
	const key = Array.from(v, (x) => Math.round(x * 1e3)).join(",")
	let row = seen.get(key)
	if (!row) seen.set(key, (row = { v: Float64Array.from(v), n: 0 }))
	row.n++
}
const uniq = [...seen.values()]
console.log(`item vectors: ${corpus.items.length} items, ${uniq.length} distinct`)

const km = kmeans(
	uniq.map((u) => u.v),
	uniq.map((u) => u.n),
	K
)

/** Cluster sizes counted in *items*, not in distinct vectors. */
const sizes = new Array(K).fill(0)
uniq.forEach((u, i) => (sizes[km.of[i]] += u.n))

/** A cluster's nearest terms, for its name and its label row. */
const term_keys = Object.keys(TABLE.terms).sort()
const term_vecs = term_keys.map((t) => Float64Array.from(TABLE.terms[t]))
function nearest_terms(center, n) {
	const scored = term_keys.map((t, i) => [t, dot(center, term_vecs[i])])
	scored.sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1))
	return scored.slice(0, n)
}

/**
 * A key off the data, not off a wish list: the first of the cluster's nearest
 * terms that is a *word* (label, event, person, tag, rule or kind — never an
 * extension, a caption or OCR), reduced to its first word and its namespace
 * head. `finances/receipts` → `finances`, `Camera Roll` → `camera`.
 */
const KEY_FIELDS = new Set(["word", "person", "rule", "kind", "tag", "folder"])
const slug = (t) =>
	t
		.split("/")[0]
		.split(/\s+/)[0]
		.toLowerCase()
		.replace(/[^a-z0-9]/g, "")

const taken = new Set()
function name_cluster(center) {
	const rows = nearest_terms(center, 24)
	let key = null
	for (const [t] of rows) {
		if (!KEY_FIELDS.has(field_of.get(t) || "")) continue
		const s = slug(t)
		if (s.length < 3 || s.length > 14 || taken.has(s)) continue
		key = s
		break
	}
	if (!key) {
		let i = 2
		key = slug(rows[0][0]) || "anchor"
		while (taken.has(key)) key = `${slug(rows[0][0])}${i++}`
	}
	taken.add(key)
	return {
		key,
		name: key[0].toUpperCase() + key.slice(1),
		terms: rows.slice(0, 3).map((r) => r[0]),
	}
}

// Order the ten along PCA-1 of their own centres, then spread hues evenly
// from 20° — so neighbours in meaning are neighbours on the wheel.
const centre_pca = pca(km.cents, 1)
const ranked = km.cents
	.map((c, i) => ({ i, x: centre_pca.project(c)[0] }))
	.sort((a, b) => a.x - b.x)

const anchors = ranked.map((row, rank) => {
	const named = name_cluster(km.cents[row.i])
	return {
		...named,
		hue: (HUE_0 + Math.round((rank * 360) / K)) % 360,
		center: km.cents[row.i],
		size: sizes[row.i],
	}
})

TABLE = write_table({
	dims: DIMS,
	model: MODEL,
	terms: term_rows,
	anchors: anchors.map((a) => ({
		key: a.key,
		name: a.name,
		hue: a.hue,
		terms: a.terms,
		center: a.center,
	})),
})
console.log(`wrote ${OUT} (${(statSync(OUT).size / 1024).toFixed(0)} KB)`)

// ── the checks ──────────────────────────────────────────────────────────

console.log("\n── anchors ──")
for (const a of anchors)
	console.log(
		`  ${String(a.hue).padStart(3)}°  ${a.key.padEnd(12)} ${String(a.size).padStart(5)} items   ${a.terms.join(" · ")}`
	)

console.log("\n── near() ──")
for (const q of ["family", "receipts", "code", "trips", "lake", "screenshot"]) {
	const hits = near(q, 8)
	console.log(`  ${q}: ${hits.map((h) => `${h.term} ${h.cos.toFixed(2)}`).join(", ")}`)
}

console.log("\n── resolve() / query() ──")
for (const q of ["jpg", "fam", "RECEIPT", "iceland", "lake trip", "zzznope", "family kids"])
	console.log(`  ${JSON.stringify(q).padEnd(15)} → ${V.resolve(q)}, query ${V.query(q) ? "hit" : "null"}`)

// Purity should spread, not pile up at one end: a pile that is one thing near
// 1, a junk drawer near 0. `PURITY_T` in `vectors.js` is the knob, and the
// raw top-two gaps below are what it was set against.
const A = await load_vectors(TABLE)
const av = A.make_vectors(corpus.items)

const gap_of = (v) => {
	let s1 = -Infinity,
		s2 = -Infinity
	for (const a of A.ANCHORS) {
		const s = dot(v, a.center)
		if (s > s1) {
			s2 = s1
			s1 = s
		} else if (s > s2) s2 = s
	}
	return s1 - s2
}
const pct = (xs) => {
	const s = [...xs].sort((a, b) => a - b)
	const at = (q) => s[Math.min(s.length - 1, Math.floor(q * s.length))]
	return [0.05, 0.25, 0.5, 0.75, 0.95].map((q) => at(q).toFixed(3)).join("  ")
}

const buckets = new Array(10).fill(0)
const item_gaps = []
let hueless = 0
for (const it of corpus.items) {
	const v = av.vec_of(it)
	const a = av.anchor_of(v)
	if (!a) hueless++
	else {
		buckets[Math.min(9, Math.floor(a.purity * 10))]++
		item_gaps.push(gap_of(v))
	}
}
console.log(`\n── purity, per item ──\n  ${buckets.join(" ")}   (hueless: ${hueless})`)

const folders = corpus.places
	.filter((p) => p.count >= 40)
	.map((p) => {
		const kids = corpus.items.filter((it) => (it.place || it.group) === p.path)
		const c = new Float64Array(DIMS)
		for (const it of kids) {
			const v = av.vec_of(it)
			for (let i = 0; i < DIMS; i++) c[i] += v[i]
		}
		unit(c)
		return { path: p.path, n: kids.length, gap: gap_of(c), a: av.anchor_of(c) }
	})
	.filter((f) => f.a)
	.sort((a, b) => b.a.purity - a.a.purity)
console.log("\n── purity, per folder (top and bottom 6) ──")
for (const f of [...folders.slice(0, 6), ...folders.slice(-6)])
	console.log(
		`  ${f.a.purity.toFixed(2)}  gap ${f.gap.toFixed(3)}  ${f.a.key.padEnd(12)} ${f.n.toString().padStart(4)}  ${f.path}`
	)
console.log("\n── top-two gap, p5 p25 p50 p75 p95 ──")
console.log(`  items   ${pct(item_gaps)}`)
console.log(`  folders ${pct(folders.map((f) => f.gap))}`)

// The whole point of baking: move the size knob and no hue moves. Only the
// idf changes, so a record's *anchor* may drift a little; the palette cannot.
const big = make_corpus(30000)
const bv = A.make_vectors(big.items)
const share = new Array(A.ANCHORS.length).fill(0)
for (const it of big.items) {
	const a = bv.anchor_of(bv.vec_of(it))
	if (a) share[a.i]++
}
let same = 0
for (const it of corpus.items) {
	const a = av.anchor_of(av.vec_of(it))
	const b = bv.anchor_of(bv.vec_of(it))
	if (a && b && a.key === b.key) same++
}
console.log("\n── the knob at 30,000 ──")
console.log(`  hues     ${A.ANCHORS.map((a) => a.hue).join(" ")}  (static, by construction)`)
console.log(`  share    ${A.ANCHORS.map((a, i) => `${a.key} ${share[i]}`).join(", ")}`)
console.log(
	`  same anchor for the 8k items: ${((100 * same) / corpus.items.length).toFixed(1)}%`
)

console.log(`\ndone in ${((Date.now() - t0) / 1000).toFixed(1)}s`)
