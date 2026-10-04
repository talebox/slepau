/**
 * **The chat's own face** (`docs/tavla.md` §0): a direct chat with the box is
 * asked once, after her first reply, for **one line** — `<emoji> <title>` — and
 * the box keeps that whole string as the conversation's own `title`
 * (`slepau/tavla/src/naming.rs`, one field, `Op::TitleSet`). This is the
 * **web's** half of the splice: the leading grapheme, when it is an emoji, is
 * the chat's face, and the rest — trimmed — is its name.
 *
 * The face stands **in place of her generic mark**, and only where that mark
 * stood **on a chat that is the box's own** ([`chat_face`]): a drawer row's
 * leading `LyraMark` (`ConvRow.svelte`) and the header's own (`Header.svelte`).
 * A room **with people** keeps its name whole — the emoji in it stays in the
 * words, because the mark beside them is the room's people and her own mark
 * there means *she is in this room*, never *this room is her*. Her lyre stays
 * everywhere it means *the words are the box's* — the message discs
 * (`MsgSlot.svelte`) and the composer — because there it names the speaker,
 * not the chat.
 *
 * **One cluster, not one code point.** `Intl.Segmenter` is the only splitter
 * the platform has, and the one that knows what a person sees as one thing: a
 * ZWJ family (`👨‍👩‍👧‍👦`) is seven code points and **one** grapheme, so a
 * title that opens with it keeps the whole family for its face rather than a
 * bare `👨`. A leading cluster that is **not** an emoji is no face at all: the
 * whole title is the name (trimmed) and the row keeps her mark — which is
 * exactly how a rename *without* an emoji goes back to the default face, and
 * how a chat nobody has named still reads.
 *
 * Pure, and a platform rule: a string in, `{face, name}` out — so
 * `face.test.js` holds it without a browser.
 */

/** What a cluster has to carry to be a face: a pictograph, or a flag's own
 *  regional indicators (which are emoji and not pictographic). */
const FACE = /[\p{Extended_Pictographic}\p{Regional_Indicator}]/u
/** A keycap — `1️⃣` is a digit, a variation selector and U+20E3, and no
 *  pictograph among them. */
const KEYCAP = /^[0-9#*]\uFE0F?\u20E3$/u

/** The platform's own grapheme splitter, made once. */
const CLUSTERS = new Intl.Segmenter(undefined, { granularity: "grapheme" })

const is_emoji = (cluster) => FACE.test(cluster) || KEYCAP.test(cluster)

/** The graphemes of `said`, in order — what a person sees, one at a time. */
const clusters = (said) => [...CLUSTERS.segment(said)].map((piece) => piece.segment)

/**
 * `{face, name}` for one title string: the **leading grapheme where it is an
 * emoji**, and the rest trimmed. `face` is `""` for a title that opens with
 * anything else (a letter, a digit, an accented name) and for nothing at all,
 * and the name is then the whole trimmed title — the caller's own fallback
 * (her mark) is what a row draws when there is no face.
 */
export function split_face(title) {
	const said = String(title ?? "").trim()
	if (!said) return { face: "", name: "" }
	const [first, ...rest] = clusters(said)
	if (!is_emoji(first)) return { face: "", name: said }
	return { face: first, name: rest.join("").trim() }
}

/**
 * **The face and the name a chat wears** — [`split_face`] where the chat is
 * **the box's own** (`hers`: you and it, nobody else —
 * `lib/rooms.js::box_thread`), and the title whole everywhere else.
 *
 * Only a chat that named itself carries `<emoji> <title>` in its own name, so
 * only that chat splices. A room with people keeps whatever emoji a person put
 * in its name *in the words*: the mark beside them is the room's people
 * (`FaceStack.svelte`), and her own mark in a room she is merely in says that,
 * not *this room is her* — a face lifted out of a group's name into that slot
 * would say neither (`Header.svelte`, `ConvRow.svelte`).
 */
export function chat_face(title, hers) {
	return hers ? split_face(title) : { face: "", name: String(title ?? "") }
}
