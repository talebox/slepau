/**
 * The tell — what the Inspector's "Add a word" actually posts.
 *
 * One act, two doors, two kinds of memory. A drop-in on a saved view goes
 * browser → kurji's fence → `POST /kurji/correct {b3s, text, label?,
 * person?, event?}` (`slepau/kurji/src/db/views.rs:1573-1620`,
 * `slepau/kurji/src/library_ends.rs:162-192`), so the words become structure
 * `POST /kurji/resolve {person}` finds again. The inspector's field used
 * to post `POST /kurji/told {b3s, text}` — a body with no structured
 * fields at all — so "Rosa is in this one", typed, was searchable text
 * and nothing else (`docs/ui/plan.md` §Owed, L5).
 *
 * This module is the part of that field that can be held still: what a
 * sentence says, given the words the box already knows. The rule is
 * deliberately narrow — **structure only what the person's own words
 * plainly name, and only in the box's own vocabulary** (a label, person
 * or event in the snapshot's marks, `snapshot.js`'s `snap.marks` — the
 * words `GET /kurji/marks` carries, which is exactly the set `/resolve`
 * and the rail's strips already answer for). Everything else stays a
 * note: it still posts as `text`, search finds the sentence, and no mark
 * is claimed the person did not make.
 *
 * A guess must never wear a name, so the field stays empty when
 *
 * - a word is known in more than one kind (a label "lake" and an event
 *   "lake"): the box can't tell which of them the person meant;
 * - two known words of one kind are named ("Rosa and Ana" as two people
 *   the box has): the wire names one field, and picking between two
 *   names it recognizes would be inventing the choice — while a name it
 *   does not know never blocks the one it does;
 * - the sentence negates the word ("Rosa isn't in this one", "not Rosa");
 * - the word only *contains* a known one ("Rosario" against "Rosa", or a
 *   hyphenated "Rosa-Maria" — a compound name is a boundary).
 *
 * Most typed sentences land here, and that is the honest answer: the
 * field says which door it will use before Send (`tell_hint`).
 */

/** The three kinds a tell can name outright — `CorrectBody`'s structured
 * fields, in the wire's own order (`slepau/kurji/src/library_ends.rs:174-182`). */
const KINDS = ["label", "person", "event"]

/** Case-blind, and blind to which apostrophe a keyboard or a phone typed
 * — both fold to the straight one, one character for one, so offsets into
 * the folded text stay true. */
const fold = (s) => String(s ?? "").toLowerCase().replace(/[’‘]/g, "'")

/** A known word is matched as its own literal text: `finances/receipts`,
 * `new year's eve` and `a+b` are words, not patterns. */
const escaped = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")

/** What counts as the inside of a word: letters and digits in any script,
 * and a hyphen — "Rosario" and "Rosa-Maria" are not "Rosa". */
const INSIDE = "\\p{L}\\p{N}-"

/** A negation, before or after the word it negates ("Rosa isn't in this
 * one", "this is not Rosa"). Both spellings, the folded apostrophe. */
const NEGATORS = new Set([
	"not", "no", "never", "none", "nobody", "nothing", "neither", "nor",
	"isn't", "isnt", "aren't", "arent", "wasn't", "wasnt", "weren't", "werent",
	"don't", "dont", "doesn't", "doesnt", "didn't", "didnt",
	"won't", "wont", "can't", "cant", "cannot", "couldn't", "couldnt",
	"shouldn't", "shouldnt", "wouldn't", "wouldnt",
	"hasn't", "hasnt", "haven't", "havent", "hadn't", "hadnt",
])

/** How many words either side of a match can negate it. Three is what
 * "Rosa is definitely not in this one" needs; a tag question ("Rosa was
 * here, wasn't she?") reads as a negation too, and stays a note — the
 * guard errs toward saying less, never more. */
const NEGATION_WORDS = 3

/** The token's own edges off — "not," and "(not" are the word "not". */
const bare = (token) => token.replace(/^[^\p{L}\p{N}']+|[^\p{L}\p{N}']+$/gu, "")

/**
 * The box's own words, by kind, out of the snapshot's marks
 * (`snapshot.js`: `snap.marks` is `${kind}:${word}` → `{kind, word,
 * marks}`). A shelf word is not here on purpose: `keep`/`tuck`/`system`
 * are judgments about placement, not names a person types
 * (`docs/kurji.md`'s write-semantics table).
 */
export function known_words(marks) {
	const words = { label: [], person: [], event: [] }
	for (const e of (marks ?? new Map()).values())
		if (words[e?.kind] && e.word) words[e.kind].push(e.word)
	return words
}

/** A known word's matcher, built once: the hint runs on every keystroke
 * and the vocabulary grows with the box, so a sentence must not rebuild
 * one regex per known word per letter. The `g` flag's own `lastIndex` is
 * safe: `standing` always runs it to the miss that resets it. */
const MATCHERS = new Map()
const matcher = (word) => {
	let re = MATCHERS.get(word)
	if (!re) MATCHERS.set(word, (re = new RegExp(`(?<![${INSIDE}])${escaped(word)}(?![${INSIDE}])`, "gu")))
	return re
}

/** Where `word` stands in the folded `text` as its own word, as
 * `[start, end)` pairs — "Rosa" never fires inside "Rosario". */
function standing(text, word) {
	const re = matcher(word)
	const out = []
	for (let m; (m = re.exec(text)); ) out.push([m.index, m.index + m[0].length])
	return out
}

/** Whether any of the words around `[start, end)` is a negation. */
function negated(text, start, end) {
	const tokens = [
		...text.slice(0, start).split(/\s+/).filter(Boolean).slice(-NEGATION_WORDS),
		...text.slice(end).split(/\s+/).filter(Boolean).slice(0, NEGATION_WORDS),
	]
	return tokens.some((t) => NEGATORS.has(bare(t)))
}

/** The folded words the box knows under more than one kind — unusable,
 * because the sentence cannot say which one it means. */
function shared_words(known) {
	const kinds = new Map()
	for (const kind of KINDS)
		for (const word of known[kind] ?? []) {
			const w = fold(word).trim()
			if (w) kinds.set(w, (kinds.get(w) ?? new Set()).add(kind))
		}
	return new Set([...kinds].filter(([, seen]) => seen.size > 1).map(([w]) => w))
}

/** The one word of `kind` the sentence plainly names, in the box's own
 * spelling, or `""` — never a second-best. */
function said_of(text, known, kind, shared) {
	const hits = []
	for (const word of known[kind] ?? []) {
		const w = fold(word).trim()
		if (!w || shared.has(w) || hits.some((h) => h.w === w)) continue
		if (standing(text, w).some(([a, b]) => !negated(text, a, b))) hits.push({ word, w })
	}
	// The longest name the words hold wins: "Rosa" inside a matched
	// "Rosa Maria" is that name, not a second person.
	const only = hits.filter((h) => !hits.some((o) => o !== h && o.w.includes(h.w)))
	return only.length === 1 ? only[0].word : ""
}

/**
 * The body for one typed sentence: always its raw words as `text`, plus
 * the structured field of every kind the sentence plainly names — and no
 * field at all for a kind it doesn't (`CorrectBody` takes an absent field
 * for "nothing said", never a null: `views.rs`'s own rule). `words` is
 * `known_words`'s shape; with none (no snapshot), every sentence is a
 * note.
 */
export function tell_body(text, words) {
	const said = String(text ?? "").trim()
	const body = { text: said }
	const known = {}
	for (const kind of KINDS) known[kind] = words?.[kind] ?? []
	const folded = fold(said)
	const shared = shared_words(known)
	for (const kind of KINDS) {
		const word = said_of(folded, known, kind, shared)
		if (word) body[kind] = word
	}
	return body
}

/** Whether a body names anything outright — the test that chooses the
 * door: `/kurji/correct` when it does, `/kurji/told` (a note) when it
 * doesn't. */
export const is_structured = (body) => KINDS.some((kind) => !!body?.[kind])

/**
 * What the field will do with these words, one quiet line under the
 * input and before Send, so the two doors are told apart at the moment
 * of the act (`docs/ui/plan.md` §Owed, L5). It reads the same
 * `tell_body` the wire does, so the sentence and the post can never
 * disagree; `""` is for an empty field, where nothing asks.
 */
export function tell_hint(text, words) {
	if (!String(text ?? "").trim()) return ""
	const body = tell_body(text, words)
	if (!is_structured(body)) return "A note — search will find it; a person, label or event filter won't."
	const named = KINDS.filter((kind) => body[kind]).map((kind) => `${kind} “${body[kind]}”`)
	return `Files as ${named.join(", ")} — every room will find it.`
}
