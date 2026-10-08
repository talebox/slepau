/**
 * Ids minted on this page: proquints, the same shape the box gives
 * everything (`babab_dabab`). A new chat is named here before the box has
 * heard of it, and every message this page sends gets one as its local key.
 */

const CONSONANTS = "bdfghjklmnprstvz"
const VOWELS = "aiou"

/** One 16-bit word as a proquint: consonant-vowel-consonant-vowel-consonant. */
export function quint(n) {
	return (
		CONSONANTS[(n >> 12) & 15] +
		VOWELS[(n >> 10) & 3] +
		CONSONANTS[(n >> 6) & 15] +
		VOWELS[(n >> 4) & 3] +
		CONSONANTS[n & 15]
	)
}

/** A fresh `xxxxx_xxxxx`: two random words. */
export function mint_id() {
	const words = new Uint16Array(2)
	crypto.getRandomValues(words)
	return `${quint(words[0])}_${quint(words[1])}`
}

/**
 * A conversation id's shape — two proquints, `babab_dabab`
 * (`slepau/tavla/src/socket.rs::valid_id`). A query string is the one place
 * this app gets an id from outside, and a malformed one is nobody's room: the
 * store would subscribe to a resource no box has and sit on an empty chat.
 */
const PROQUINT = /^[bdfghjklmnprstvz][aiou][bdfghjklmnprstvz][aiou][bdfghjklmnprstvz]_[bdfghjklmnprstvz][aiou][bdfghjklmnprstvz][aiou][bdfghjklmnprstvz]$/

/** Is `value` an id of that shape? `null` and `undefined` are not. */
export const is_id = (value) => PROQUINT.test(value)
