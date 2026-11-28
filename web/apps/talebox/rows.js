/**
 * **One row, assembled by the shape that draws it** — `ScreenRow.svelte` reads
 * thirty-four fields off one `row` object (the count is `rows.test.js`'s, read
 * from the component's own markup and never kept here), and five call sites used
 * to hand-build a different subset each: `Screens.svelte`'s head and rows, its
 * `own_row`, `ScreensPanel.svelte`'s picker row and `rilti/Bar.svelte`'s strip.
 * A field a caller forgets is not an error — it is the literal word `undefined`
 * on the glass, which the owner has hit twice (`line`; and `pending`/`clock`
 * before it).
 *
 * So every row is assembled here, by the one builder its shape has, and **every
 * field the drawing reads is written down with its empty word**: a fact nobody
 * knew is a decision, not a hole. A builder that carried a field the row does
 * not read is the other half of the same rule — a fact nobody draws — and
 * `rows.test.js` fails both.
 *
 * **Builders assemble; they do not read or re-derive.** The folds stay with the
 * surfaces that own them (`Screens.svelte`'s `words_of_row`/`holds_of`,
 * `ScreensPanel.svelte`'s `row_facts`, `rilti/Bar.svelte`'s `strip_of_bar`): a
 * fact has one owner, and a builder is not a second one.
 *
 * The builders are named for the `shape` each answers, not for the caller that
 * happens to mount it — `panel`'s row is the picker's today, but the shape is
 * what the row is.
 */

/** **Every field `ScreenRow.svelte` reads, at its empty word** — the one place a
 *  builder can forget nothing. `""` is "there is no such word", `false` is "the
 *  press cannot act" (`ScreenRow` draws the glyph dimmed, never absent), `null`
 *  is "there is no wave / raw row / live echo", and `tone: "sending"` is the
 *  faint line's resting ink (`ScreenRow`'s own default). */
const EMPTY = {
	// the room's card
	device: "",
	attach: "",
	door: "",
	sleeve: "",
	title: "",
	line: "",
	clock: "",
	wave: null,
	prev: false,
	toggle: false,
	skip: false,
	// the panel's picker row and its live echo
	here: false,
	row: null,
	name: "",
	state: "",
	home: "",
	held: "",
	age: "",
	strip: null,
	pending: null,
	// the bar's strip
	open: "",
	sleeve_kind: "",
	act: "",
	said: "",
	tone: "sending",
	stopped: "",
	door_on: false,
	prev_say: "",
	skip_say: "",
	take: "",
	readout: "",
	place: "",
	say: "",
	own: false,
};

/**
 * **The screen this hand is on** — `read`: the row that *is* the screen, so it
 * says what the screen says (`words`), keeps the release at its end (`door`),
 * and hands back every press the bar's fold owns. Its mark is the screen's, in
 * the accent (`ScreenRow`'s `identity`).
 */
export function row_of_read({ device = "", door = "", words = {}, clock = "", wave = null, prev = false, toggle = false, skip = false } = {}) {
	return {
		...EMPTY,
		device,
		door,
		sleeve: words.cover ?? "",
		title: words.strong ?? "",
		line: words.faint ?? "",
		clock,
		wave,
		prev,
		toggle,
		skip,
	};
}

/**
 * **A screen this hand is not on** — `screen`: a screen holding something says
 * what it is playing (`words`); one holding nothing says the name it was given
 * and where it rests (`name`, `idle`) — a device id is a handle, never glass
 * (`docs/vidni.md` §7.5, §7.13). Its `attach` word is what makes the whole card
 * a door, and its mark is the screen's, unlit.
 */
export function row_of_screen({
	device = "",
	attach = "",
	words = {},
	holding = false,
	name = "",
	idle = "",
	rest_cover = "",
	clock = "",
	wave = null,
	prev = false,
	toggle = false,
	skip = false,
} = {}) {
	return {
		...EMPTY,
		device,
		attach,
		// **a screen holding nothing wears what it rests on** (§7.5): the row draws
		// what is *showing* first (`words.cover`), and a resting screen has only the
		// picture its `idle` names — without this an idle picture drew no sleeve at all
		// (the owner, 2026-12-03)
		sleeve: words.cover || rest_cover || "",
		title: holding ? (words.strong ?? "") : name,
		line: holding ? (words.faint ?? "") : idle,
		clock,
		wave,
		prev,
		toggle,
		skip,
	};
}

/**
 * **This hand's own body** — `sound`: no device, so no screen's name and no
 * cast-to word; its one door is the cast card's (`door`), and its facts are the
 * element's (`Screens.svelte`'s `own_row`). The row adds the *This device* lead
 * and the palm's mark itself (`identity`), so neither is a fact here.
 */
export function row_of_sound({
	door = "",
	sleeve = "",
	title = "",
	line = "",
	clock = "",
	wave = null,
	prev = false,
	toggle = false,
	skip = false,
} = {}) {
	return {
		...EMPTY,
		door,
		sleeve,
		title,
		line,
		clock,
		wave,
		prev,
		toggle,
		skip,
	};
}

/**
 * **The picker's row** — `panel`: `ScreensPanel.svelte`'s `row_facts` owns the
 * words (its loud line, its state word, its home and holder), and this only
 * carries them, with the raw stage row (`row`, for the echo's `data-cast-*`
 * hooks), the live echo (`strip`) and the act in flight (`pending`). The whole
 * line is the door, so its word is `attach`.
 */
export function row_of_panel({
	row = null,
	here = false,
	name = "",
	title = "",
	state = "",
	home = "",
	held = "",
	age = "",
	strip = null,
	pending = null,
	attach = "",
} = {}) {
	return {
		...EMPTY,
		row,
		here,
		name,
		title,
		state,
		home,
		held,
		age,
		strip,
		pending,
		attach,
	};
}

/**
 * **rilti's strip** — `bar`: the sleeve and its two words are one press
 * (`open`), the transport is the row's right end, and the numbers ride the
 * peaks (`readout`, `place`, `say`). `Bar.svelte` owns every fold; this writes
 * the shape the drawing reads, and its mark is none (`identity` — the bar
 * carries its own door).
 */
export function row_of_bar({
	open = "",
	sleeve = "",
	sleeve_kind = "",
	title = "",
	act = "",
	said = "",
	tone = "sending",
	line = "",
	stopped = "",
	door = "",
	door_on = false,
	prev = false,
	toggle = false,
	skip = false,
	prev_say = "",
	skip_say = "",
	take = "",
	wave = null,
	readout = "",
	place = "",
	say = "",
	own = false,
} = {}) {
	return {
		...EMPTY,
		open,
		sleeve,
		sleeve_kind,
		title,
		act,
		said,
		tone,
		line,
		stopped,
		door,
		door_on,
		prev,
		toggle,
		skip,
		prev_say,
		skip_say,
		take,
		wave,
		readout,
		place,
		say,
		own,
	};
}
