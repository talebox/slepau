/**
 * vectors.js — real sentence embeddings for the playground corpus, baked.
 *
 * The browser never runs a model. In the real system a box embeds at ingest
 * and the client only ever receives vectors, so the playground does the same
 * thing: `vecs.json` holds one 64-d unit vector per *term* the corpus can
 * say, computed offline by `gen_vecs.mjs` with `Xenova/all-MiniLM-L6-v2`
 * (384-d, mean-pooled) and PCA'd down to 64.
 *
 * The anchors are baked for a harder reason: **anchors get hues.** They were
 * clustered once, over the 8,000-item corpus, and nothing recomputes them.
 * Move the size knob to 30,000 and every hue stays exactly where it was.
 *
 * This file is the single source of truth for *what terms an item
 * contributes* — `gen_vecs.mjs` imports `fields_of` from here so the table it
 * bakes can never drift from the table this reads.
 *
 * ── What an item says, and how loudly ───────────────────────────────────
 *
 *   words       3     labels, events and told names (own + inherited)
 *   people      3     told names — and since a told name is always in `words`
 *                     too, the dedupe means this row never actually fires
 *   rule_labels 2     camera | screenshot | whatsapp | download
 *   caption     2     the look's whole sentence, as one term
 *   tags        1.5
 *   kind        1     image | video | code | …
 *   folder      1     the folder names on the way down
 *   seen_text   1     OCR, only when it is a phrase and not a paragraph
 *   when_guess  0.5   "1990s", "1996"
 *   ext         0.5
 *
 * A term is counted once per item, at the first (heaviest) weight it earns.
 *
 * **What is never embedded:** the filename, the id, the b3, the path, the
 * machine host. MiniLM on `IMG_20190712_WA0032.jpg` is noise, and in the real
 * system the signal lives in the caption and the placard, not the name.
 *
 * Plain ESM. No Node builtins, no top-level await, one static JSON import.
 */

import table from "./vecs.json"

/** How wide a vector is. 64, after PCA off MiniLM's 384. */
export const DIMS = table.dims

/** What did the embedding, for a footer that wants to say so. */
export const MODEL = table.model

/** The static weight per source, before idf. */
export const WEIGHTS = {
	word: 3,
	person: 3,
	rule: 2,
	caption: 2,
	tag: 1.5,
	kind: 1,
	folder: 1,
	seen: 1,
	when: 0.5,
	ext: 0.5,
}

/**
 * OCR longer than this is a paragraph, and a paragraph's mean vector is mush.
 * The corpus's longest `seen_text` is 25 characters, so nothing is actually
 * cut today — the cap is here so a longer one would be dropped, not averaged.
 */
const SEEN_MAX = 90

/**
 * Softmax temperature for `anchor_of`'s purity, set against the corpus's real
 * top-two gaps (`gen_vecs.mjs` prints them): a folder's gap runs 0.06 at the
 * 5th percentile to 0.75 at the 95th. At 0.2 that reads 0.15 for a junk
 * drawer, ~0.7 in the middle and 0.95+ for a pile that is one thing. Sharper
 * than this and everything pins at 1.
 */
const PURITY_T = 0.2

// ── the term table ──────────────────────────────────────────────────────

const TERMS = new Map()
for (const [term, row] of Object.entries(table.terms)) TERMS.set(term, Float32Array.from(row))

/** Lowercase → the term key that owns it. First in table order wins. */
const LOWER = new Map()
for (const term of TERMS.keys()) {
	const l = term.toLowerCase()
	if (!LOWER.has(l)) LOWER.set(l, term)
}

/** Shortest first, then alphabetical — so a fuzzy hit is deterministic. */
const BY_LEN = [...TERMS.keys()]
	.map((term) => ({ term, lower: term.toLowerCase() }))
	.sort((a, b) => a.lower.length - b.lower.length || (a.lower < b.lower ? -1 : 1))

/**
 * The ten hue-bearing directions, clustered once over the 8,000-item corpus
 * and ordered along PCA-1 of their own centres, so neighbours in meaning are
 * neighbours on the wheel. `center` is unit length; `terms` are the three
 * nearest terms, which is where `key` and `name` came from.
 * @type {{key: string, name: string, hue: number, center: Float32Array, terms: string[]}[]}
 */
export const ANCHORS = table.anchors.map((a) => ({
	key: a.key,
	name: a.name,
	hue: a.hue,
	center: Float32Array.from(a.center),
	terms: a.terms,
}))

// ── small vector arithmetic ─────────────────────────────────────────────

const dot = (a, b) => {
	let s = 0
	for (let i = 0; i < a.length; i++) s += a[i] * b[i]
	return s
}

/** Normalises in place. A zero vector stays zero. */
const unit = (v) => {
	const n = Math.sqrt(dot(v, v))
	if (n) for (let i = 0; i < v.length; i++) v[i] /= n
	return v
}

/**
 * Cosine similarity, -1..1. Safe on non-unit and on zero vectors (0).
 * @param {Float32Array|number[]} a
 * @param {Float32Array|number[]} b
 * @returns {number}
 */
export function cosine(a, b) {
	if (!a || !b) return 0
	const n = Math.sqrt(dot(a, a)) * Math.sqrt(dot(b, b))
	return n ? dot(a, b) / n : 0
}

// ── what an item contributes ────────────────────────────────────────────

/**
 * Path plumbing: `hosts`, and the components of the ingest root a person
 * picked rather than a folder they made — `/home/anna`, `/Users/anna`,
 * `/mnt/attic`, `/storage/emulated/0`. `attic` survives, because a person
 * named that one; `home` and `anna` name no content. The machine segment goes
 * too, and so does any pure number (`Documents/taxes/2019`).
 */
const FURNITURE = new Set(["hosts", "home", "users", "mnt", "storage", "emulated", "anna", "ruben"])

/**
 * The folder names on the way down to an item. A drop has no tree path, so
 * its group carries the dropped folder instead; a chain group is one owner
 * and a timestamp and carries no folder at all.
 */
function folder_segs(it) {
	const p = it.place || it.group || ""
	if (!p || p.startsWith("chain/")) return []
	const segs = p.split("/")
	// `drop/<batch>` is a receipt number; what follows it is a real folder.
	const rest = segs[0] === "drop" ? segs.slice(2) : segs
	return rest.filter(
		(s) => s && !FURNITURE.has(s.toLowerCase()) && s !== it.machine && !/^\d+$/.test(s)
	)
}

/**
 * Every term an item contributes, with its static weight and which field it
 * came from. One walk, so `terms_of` and the generator's readable-form
 * transforms can never disagree about what the corpus says.
 *
 * Rule labels come first on purpose: they already ride inside `it.words`
 * (`own`, with `source: "rule"`), and the table above says they are the
 * weaker signal — so they claim their own weight before `words` can.
 *
 * @param {object} it — one corpus item
 * @returns {[string, number, string][]} `[term, weight, field]`
 */
export function fields_of(it) {
	const out = []
	const seen = new Set()
	const add = (term, weight, field) => {
		const t = typeof term === "string" ? term.trim() : ""
		if (!t || seen.has(t)) return
		seen.add(t)
		out.push([t, weight, field])
	}
	for (const w of it.rule_labels || []) add(w, WEIGHTS.rule, "rule")
	for (const w of it.words || []) add(w, WEIGHTS.word, "word")
	for (const p of it.people || []) add(p, WEIGHTS.person, "person")
	add(it.caption, WEIGHTS.caption, "caption")
	for (const t of it.tags || []) add(t, WEIGHTS.tag, "tag")
	add(it.kind, WEIGHTS.kind, "kind")
	for (const s of folder_segs(it)) add(s, WEIGHTS.folder, "folder")
	if (it.seen_text && it.seen_text.length <= SEEN_MAX) add(it.seen_text, WEIGHTS.seen, "seen")
	add(it.when_guess, WEIGHTS.when, "when")
	add(it.ext, WEIGHTS.ext, "ext")
	return out
}

/**
 * An item's terms and their static weights.
 * @param {object} it
 * @returns {[string, number][]} `[term, weight]`
 */
export function terms_of(it) {
	return fields_of(it).map(([t, w]) => [t, w])
}

// ── looking a typed word up ─────────────────────────────────────────────

/**
 * The term key a typed word lands on: exact, then lowercased, then the
 * shortest term it prefixes, then the shortest term that contains it.
 * @param {string} q
 * @returns {string|null}
 */
export function resolve(q) {
	const s = typeof q === "string" ? q.trim() : ""
	if (!s) return null
	if (TERMS.has(s)) return s
	const l = s.toLowerCase()
	const hit = LOWER.get(l)
	if (hit) return hit
	if (l.length < 2) return null
	for (const t of BY_LEN) if (t.lower.startsWith(l)) return t.term
	for (const t of BY_LEN) if (t.lower.includes(l)) return t.term
	return null
}

/**
 * A term's unit vector, through the same ladder as `resolve`. `null` when
 * nothing matches — an unknown word has no direction and saying otherwise
 * would tint the grid for a typo.
 *
 * The array is the table's own. Do not mutate it.
 * @param {string} term
 * @returns {Float32Array|null}
 */
export function term_vec(term) {
	const key = resolve(term)
	return key ? TERMS.get(key) : null
}

/**
 * A unit vector for what somebody typed, or `null` if none of it landed.
 * One word is looked up whole. Several words are tried whole first (so
 * "lake trip" finds the event), then averaged over the parts that hit —
 * nothing invented, every component came from a real term.
 * @param {string} text
 * @returns {Float32Array|null}
 */
export function query(text) {
	const s = typeof text === "string" ? text.trim() : ""
	if (!s) return null
	const whole = term_vec(s)
	if (whole) return Float32Array.from(whole)
	const parts = s.split(/\s+/)
	if (parts.length < 2) return null
	const acc = new Float32Array(DIMS)
	let hits = 0
	for (const p of parts) {
		const pv = term_vec(p)
		if (!pv) continue
		hits++
		for (let i = 0; i < DIMS; i++) acc[i] += pv[i]
	}
	return hits ? unit(acc) : null
}

/**
 * The `k` nearest terms to a term, for tuning and for a "did you mean" row.
 * The term itself is left out.
 * @param {string} term
 * @param {number} k
 * @returns {{term: string, cos: number}[]}
 */
export function near(term, k = 8) {
	const key = resolve(term)
	if (!key) return []
	const v = TERMS.get(key)
	const out = []
	for (const [t, tv] of TERMS) {
		if (t === key) continue
		out.push({ term: t, cos: dot(v, tv) })
	}
	out.sort((a, b) => b.cos - a.cos || (a.term < b.term ? -1 : 1))
	return out.slice(0, k)
}

/**
 * Which anchor a vector belongs to, and how sure that is.
 *
 * `purity` is the winner's share of a two-way softmax against the runner-up,
 * rescaled to 0..1: near 1 when a pile is one thing, near 0 for a junk
 * drawer. `null` for a missing or zero vector — an item that said nothing
 * gets no hue.
 *
 * @param {Float32Array|number[]} vec
 * @returns {{i: number, key: string, hue: number, purity: number}|null}
 */
export function anchor_of(vec) {
	if (!vec || !dot(vec, vec)) return null
	let i1 = -1,
		s1 = -Infinity,
		s2 = -Infinity
	for (let i = 0; i < ANCHORS.length; i++) {
		const s = dot(vec, ANCHORS[i].center)
		if (s > s1) {
			s2 = s1
			s1 = s
			i1 = i
		} else if (s > s2) s2 = s
	}
	if (i1 < 0) return null
	const a = ANCHORS[i1]
	const gap = s2 === -Infinity ? 1 : s1 - s2
	return { i: i1, key: a.key, hue: a.hue, purity: Math.tanh(gap / (2 * PURITY_T)) }
}

// ── the corpus-shaped half ──────────────────────────────────────────────

/**
 * Binds the static table to one corpus: document frequencies are counted
 * over *these* items, and every item's vector is memoised by id.
 *
 * Only `vec_of` depends on the corpus. `query`, `anchor_of`, `cosine` and
 * `near` are the module's own and are handed back for convenience, so a room
 * needs one import and one call.
 *
 * @param {object[]} items — `make_corpus().items`
 */
export function make_vectors(items) {
	const N = items.length || 1
	const df = new Map()
	for (const it of items) for (const [t] of terms_of(it)) df.set(t, (df.get(t) || 0) + 1)
	const idf = new Map()
	for (const [t, n] of df) idf.set(t, Math.log(1 + N / (1 + n)))

	const cache = new Map()

	/**
	 * An item's unit vector: the idf-weighted mean of its terms. Zero — and
	 * so hueless — only if the table knows none of its words.
	 * @param {object} it
	 * @returns {Float32Array}
	 */
	function vec_of(it) {
		let v = cache.get(it.id)
		if (v) return v
		v = new Float32Array(DIMS)
		let total = 0
		for (const [t, w] of terms_of(it)) {
			const tv = TERMS.get(t)
			if (!tv) continue
			const k = w * idf.get(t)
			for (let i = 0; i < DIMS; i++) v[i] += k * tv[i]
			total += k
		}
		if (total) for (let i = 0; i < DIMS; i++) v[i] /= total
		unit(v)
		cache.set(it.id, v)
		return v
	}

	/** What `log(1 + N / (1 + df))` came out as, for a debug row. */
	const idf_of = (term) => idf.get(term) || 0

	return { vec_of, query, anchor_of, cosine, near, idf_of, df, N }
}
