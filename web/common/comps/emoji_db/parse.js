/**
 * The emoji index, parsed bare: the trie the picker greps, without the
 * browser's `fetch` (`index.js`) or the picker that paints it
 * (`Emojis.svelte`). Split out so `parse.test.js` can hold the rule against
 * the real `emoji_index2.db` with `node --test` and no socket.
 */
import { BufferReader } from "./buffers.js"
import { words } from "../../utils/match.js"

/**
 * Parse the database into a search function `(query: String) -> [{emoji, name}]`.
 *
 * The trie's own words are the emoji's name and tags, one word per path — so
 * walking a query word to its node answers *does any of this emoji's words
 * start with it*, which is the household's rule
 * (`@utils/match::holds`) and nothing emoji-specific. What this file adds is
 * the index behind it: the three queries a person types are cut by
 * `@utils/match::words` (lowercased, split on non-alphanumerics, deduped) and
 * an emoji shows only when **every** word lands, exactly as a note does.
 * (The old sort by "how many words landed" is gone with it: under that rule
 * every hit lands every word, so the rank separated nothing, and the order is
 * the index's own — the db's emoji order.)
 */
export function build_search(buffer) {
	/* ---- 1. Load everything into a reader --- */
	const reader = new BufferReader(buffer)
	/* ---- 2. Emoji table --------------------- */
	const emojis = []
	const names = []
	const emojiCount = reader.readVarUint()
	for (let i = 0; i < emojiCount; i++) {
		emojis.push(reader.readString())
		names.push(reader.readString())
	}
	function read_node() {
		let list_length = reader.readU8()
		const list = []
		const children = {}
		for (let i = 0; i < list_length; ++i) list.push(reader.readVarUint())
		let continues = false
		do {
			let ch_continues = reader.readU8()
			if (ch_continues > 0) {
				continues = !!((ch_continues >> 7) & 1)
				let ch = String.fromCharCode(ch_continues & 0x7f)
				children[ch] = read_node()
			}
		} while (continues)
		return { list, children }
	}
	const root = read_node()

	/** Every emoji whose index holds a word starting with `word`. */
	function get_emoji_list(word, node = root) {
		let ch = word[0]
		if (!ch) return node.list
		let child = node.children[ch]
		if (!child) return []
		return get_emoji_list(word.slice(1), child)
	}

	function search(query) {
		const asked = words(query)
		if (!asked.length) return []
		/* The household rule: every word must start a word of the field. Each
		   word's node list is "this word landed"; the answer is their meet. A
		   `Set` per word both dedupes (one emoji can reach a node by two of its
		   own words) and keeps the meet cheap. */
		const lists = asked.map((word) => new Set(get_emoji_list(word)))
		const ids = [...lists[0]].filter((id) => lists.every((list) => list.has(id)))
		return ids.map((id) => ({ emoji: emojis[id], name: names[id] }))
	}
	return search
}
