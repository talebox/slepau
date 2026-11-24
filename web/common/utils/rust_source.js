/**
 * **A Rust constant, read out of its source** — how a cell holds a number (or a
 * closed vocabulary) that a page may only *copy*.
 *
 * The copies are real and they have to be: a browser cannot call into
 * `slepau/chunk`, and the box cannot import `web/`. What must not happen is a
 * **silent** second spelling — two files saying `45_000` and `45000` and
 * drifting apart over a release. So the owner is read out of the `.rs` itself
 * and the copy is compared with it, and a cell that drifts names the file and
 * both numbers instead of re-asserting one literal on both sides (which is a
 * cell that can never go red).
 *
 *     const rust = read("../../../slepau/chunk/src/db/cue.rs")
 *     assert.equal(STAGE_FRESH_MS, rust_const(rust, "STAGE_FRESH_MS"), "…")
 *
 * The value is parsed, not grepped: `2 * 60 * 1000` is twenty thousand years'
 * worth of arithmetic nobody should hand-simplify, and `["media", "unknown"]`
 * is a list. A leading `b` before a double-quoted literal is Rust's **byte
 * string** (`b"…"`, how a `&[u8]` const is written) and parses as that same
 * string. Only literal integer arithmetic is understood — anything else is
 * refused loudly, because a cell that silently gives up is the drift it was
 * written to catch.
 */

/** The declaration, whatever it is `pub` or not, and whatever its type is
 *  (`[usize; 6]` has a `;` in it, so the type is read up to the `=`). */
const declaration = (name) => new RegExp(`\\n\\s*(?:pub )?const ${name}\\s*:[^=]*=\\s*([^;]+);`)

/**
 * **`NAME`'s value**, out of a Rust source: a number, a string, or an array of
 * those. `where` is the file as a person would say it (`db/cue.rs`), only ever
 * used to say what went wrong.
 */
export function rust_const(source, name, where = "the source") {
	const found = declaration(name).exec(String(source))
	if (!found) throw new Error(`${where} has no \`const ${name}\` — the owner of that value moved`)
	return value_of(found[1].trim(), `\`${name}\` in ${where}`)
}

/** One Rust value expression: `[a, b, c]`, a quoted string (a `b"…"` byte
 *  string is the same string), or integer maths. */
function value_of(expr, where) {
	if (expr.startsWith("[")) {
		if (!expr.endsWith("]")) throw new Error(`${where} opens a list that does not close: ${expr}`)
		const body = expr.slice(1, -1).trim()
		if (!body) return []
		return body.split(",").map((item) => value_of(item.trim(), where))
	}
	if (expr.startsWith('b"')) return value_of(expr.slice(1), where)
	if (expr.startsWith('"')) {
		try {
			return JSON.parse(expr)
		} catch {
			throw new Error(`${where} is a string that does not parse: ${expr}`)
		}
	}
	return integer_of(expr, where)
}

/**
 * **An integer expression of literals** — `45_000`, `2 * 60 * 1000` — as Rust
 * writes it. `_` separators are only how a number is read, so they go; the
 * arithmetic stays, and `/` floors like an integer's. A signed literal or a
 * `u64::MAX` is refused rather than guessed at.
 */
function integer_of(expr, where) {
	const text = expr.replace(/_/g, "").replace(/\s+/g, "")
	if (!/^[\d*+()/-]+$/.test(text)) throw new Error(`${where} is not one integer expression: ${expr}`)
	let at = 0
	const factor = () => {
		if (text[at] === "(") {
			at += 1
			const inner = sum()
			if (text[at] !== ")") throw new Error(`${where} has a bracket that does not close: ${expr}`)
			at += 1
			return inner
		}
		const digits = /^\d+/.exec(text.slice(at))
		if (!digits) throw new Error(`${where} is missing a number: ${expr}`)
		at += digits[0].length
		return Number(digits[0])
	}
	const product = () => {
		let value = factor()
		while (text[at] === "*" || text[at] === "/") {
			const op = text[at]
			at += 1
			value = op === "*" ? value * factor() : Math.floor(value / factor())
		}
		return value
	}
	const sum = () => {
		let value = product()
		while (text[at] === "+" || text[at] === "-") {
			const op = text[at]
			at += 1
			value = op === "+" ? value + product() : value - product()
		}
		return value
	}
	const value = sum()
	if (at !== text.length) throw new Error(`${where} is not one integer expression: ${expr}`)
	return value
}
