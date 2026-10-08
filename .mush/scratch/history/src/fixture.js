/**
 * The steps the fake store and the HTTP door answer with — one note's history,
 * oldest last. Twenty, so a phone's sheet really overflows and the listing's
 * own scroll is visible (`History.svelte`'s `.history.embedded`).
 */
export const ID = "riguh_habuf"
const now = Math.floor(Date.now() / 1000)
const WHO = ["anna", "john", "mel", "you"]
export const STEPS = Array.from({ length: 20 }, (_, n) => ({
	id: ID,
	n,
	at: now - n * 5400 - 90,
	by: WHO[n % WHO.length],
	title: "Trip",
	bytes: 440 + ((n * 173) % 1900),
}))
export const VIEW = {
	id: ID,
	props: { title: "Trip", parents: [] },
	body: "Pack socks\n",
	value_hash: "8811",
	owner: "john",
}
export const VALUE = `# Trip\n\nPack socks\n\nid: tikat_furim\n`
