/**
 * **The models table, read** — the pure half of `Catalogue.svelte` and of the
 * `binding` kind in `Knob.svelte` (docs/auth_super.md, §10).
 *
 * The box has one **catalogue** of model rows — a name, an address, the caps
 * it serves, and a key it may hold — and six **bindings**, each asking for a
 * row that can do one job: think, answer quickly, judge, embed, hear, draw.
 * `GET /auth/settings` carries the box's whole vocabulary of `input>output`
 * caps, so nothing here knows a cap by name: a binding says its own `cap` and
 * the vocabulary says what that means in words a person reads.
 *
 * Dependency-free on purpose, like `claims.js` and `reclaim.js` — so the
 * sentence a person reads is a function `node --test` can run.
 */

/**
 * The rows **as the page has them**: the in-flight list where somebody has
 * edited it — even down to empty, which is a real answer — else what the
 * door's answer said the box still implies.
 */
export const rows_in_flight = (knob, rows) =>
	Array.isArray(rows) ? rows : knob?.value ?? [];

/**
 * **A cap, as a person reads it.** The box spells its vocabulary
 * `input>output` (`config/knobs.toml`); the page says the same thing with an
 * arrow — `text->text` — which is all a cap ever was: what goes in, and what
 * comes out. The `sentence` each cap carries is what those words mean, and it
 * is a tooltip here rather than a label.
 */
export const cap_said = (name) => String(name ?? "").replace(">", "->");

/**
 * What a row says it can do: one chip per cap in the box's own vocabulary,
 * in the vocabulary's order, `on` where the row declares it.
 *
 * The chip says the cap — `text->image` — and carries the sentence that
 * explains it as a tooltip, so a keeper reads the vocabulary the box and the
 * refusals use, and can still find out what it means.
 */
export const row_labels = (row, caps) =>
	(caps ?? []).map((c) => ({
		name: c.name,
		said: cap_said(c.name),
		sentence: c.sentence ?? c.name,
		on: (row?.caps ?? []).includes(c.name),
	}));

/**
 * The rows this binding may pick, in the catalogue's order.
 *
 * `can` is whether the row serves the binding's cap; `said` is that cap in the
 * page's own spelling, so a row that can't is drawn `no text->image` rather
 * than silently missing from the list — and `sentence` is what the cap's
 * words are, for the places the page wants a sentence.
 */
export function options_for(binding, rows, caps) {
	const cap = (caps ?? []).find((c) => c.name === binding?.cap);
	return (rows ?? []).map((row) => ({
		name: row.name ?? "",
		can: (row.caps ?? []).includes(binding?.cap),
		said: cap_said(binding?.cap),
		sentence: cap?.sentence ?? "",
	}));
}

/**
 * One option per **name**, the first row wearing it winning.
 *
 * A binding picks a row by name, so two rows with the same name are one pick
 * as far as a select is concerned — and Svelte's keyed each refuses duplicate
 * keys outright, so an unnamed row typed twice must not take the page down.
 */
export const unique_names = (rows) => {
	const seen = new Set();
	const out = [];
	for (const row of rows ?? []) {
		if (seen.has(row.name)) continue;
		seen.add(row.name);
		out.push(row);
	}
	return out;
};

/**
 * The rows as the door wants them written.
 *
 * `key_set` is the door's answer to the page — *whether* the box holds a key
 * — never a value the page sends back, so it is stripped here.
 *
 * The key itself is write-only: a row the keeper did not touch carries **no
 * `key` at all** and the box keeps the one it holds; a typed key is the
 * string; `Clear it` is `""`.
 */
export const wire_rows = (rows) =>
	(rows ?? []).map((row) => {
		const out = {
			name: row.name ?? "",
			url: row.url ?? "",
			caps: [...(row.caps ?? [])],
		};
		if (typeof row.key === "string") out.key = row.key;
		return out;
	});
