/**
 * **The room's sections, and the path each one lives at.**
 *
 * The owner (2026-10-16): *give each section speech|music|pipeline a path so a
 * reload doesn't take me off the section.* Until now the switch was a local
 * variable — `Audio.svelte`'s own note said it outright: *the choice is not in
 * the URL* — so a reload, a link or the back button always landed back on
 * Speech. Now the path is the state: `/play/audio` is the room, each page is
 * `/play/audio/<section>`, and `Audio.svelte` takes the route's own `section`
 * param (`Index.svelte`'s `audio/:?section`) so the switch **navigates** and
 * the page follows the URL rather than the click.
 *
 * Pure: no DOM, no router, no store — the rule is held by cells, and the
 * pixels lane walks it end to end.
 */

/** The room's pages, in the order the switch draws them. The first is what a
 *  path that names no section means. */
export const SECTIONS = ["speech", "music", "pipeline"];

/** Where the play app is mounted (`Index.svelte`'s `Router basepath`). */
export const PLAY_BASE = "/play";

/** The audio room — three pages behind one switch. */
export const AUDIO_ROOM = `${PLAY_BASE}/audio`;

/** **The voice the speech page starts on** (the owner, 2026-10-16: *default to
 *  hallie*). Its one reader is `Audio.svelte`'s composer pick — the voice
 *  session chooses its own pair (`pipeline.js::DEFAULT_VOICE` +
 *  `DEFAULT_INSTRUCTIONS`), because that is the page that sends an
 *  instruction with it. */
export const ROOM_VOICE = "hallie";

/** The section a pathname names, or `speech` when it names none: `/play/audio`,
 *  `/play/audio/`, `/play/audio/nonsense` and `""` are all the first page, and
 *  a query or a fragment is no part of the name. */
export const section_of = (pathname) => {
	const path = String(pathname ?? "")
		.split("?")[0]
		.split("#")[0]
		.replace(/\/+$/, "");
	const last = path.split("/").pop();
	return SECTIONS.includes(last) ? last : SECTIONS[0];
};

/** The path a section lives at — `/play/audio/music`. A name that is no section
 *  answers the first page's path, the same way `section_of` answers it. */
export const section_path = (section) =>
	`${AUDIO_ROOM}/${SECTIONS.includes(section) ? section : SECTIONS[0]}`;
