/**
 * **The shelf, read and asked** — the Artists tab's two calls, kept out of the
 * component.
 *
 * The grouping is not here (`docs/rilti.md`, slice 1): the app reads the audio
 * rows from kurji's one paged listing door (`views/{id}/paged`, `kind:
 * "audio"`) and hands them to `POST /rilti/shelf`, and the box folds them
 * (`slepau/rilti/src/shelf.rs`). Server-side on purpose: two clients that
 * folded their own rows could group the same library differently, and the
 * shelf is one answer.
 *
 * **Kurji's socket is imported, not dialed again.** The app's carried bridge
 * holds one connection per stream and hands every frame to every socket on it
 * (`app/src/bridge.js`, CARRIED) — a second `SocketDB("/kurji/stream")` would
 * be a second id space on one channel, and the two would answer each other's
 * asks. Chunk's media picker reads the same store for the same reason.
 */
import { fetchJson } from "@utils/network";
import { db } from "../kurji/store";

/** The page size the listing door's own cap allows (`MAX_PAGE_LIMIT`, 100). */
export const PAGE = 100;

/** A one-off ask on kurji's socket, with the reason a refusal carries handed
 *  up as a sentence (the house's errors are strings a view renders). */
const ask = (message) =>
	db.send_promise(message).then(
		([value]) => value,
		(why) =>
			Promise.reject(
				typeof why === "string" ? why : (why?.[0] ?? "The box didn't answer."),
			),
	);

/** The home view's row out of the socket's `views` list — the row the box
 *  marks `root`. No root row is a box this build can't read, said honestly. */
export const home_of = (list) =>
	Array.isArray(list) ? list.find((v) => v.root) : undefined;

/**
 * The whole audio listing, paged by cursor: `{rows, complete, said}`.
 *
 * `complete: false` is the door's honesty line (`slepau/kurji/src/socket.rs`,
 * `dispatch`) — a membership that could not be resolved, or a cursor that left
 * the order between two pages. The shelf draws it rather than presenting a
 * partial listing as the library.
 */
export async function rows_of() {
	const home = home_of(await ask({ resource: "views" }));
	if (!home) throw "This box hasn't answered with a home view yet.";
	const rows = [];
	let cursor;
	let complete = true;
	let said = "";
	for (;;) {
		const query = { kind: "audio", limit: PAGE, ...(cursor ? { cursor } : {}) };
		const page = await ask({
			resource: `views/${home.id}/paged`,
			value: JSON.stringify(query),
		});
		const data = Array.isArray(page?.data) ? page.data : [];
		rows.push(...data);
		if (page?.complete === false) {
			complete = false;
			said = page.reason ?? "";
			break;
		}
		// A page shorter than the limit **it** asked for is the end.
		if (data.length < (page?.query?.limit ?? PAGE)) break;
		cursor = { after: data[data.length - 1].id };
	}
	return { rows, complete, said };
}

/** The shelf: the rows in, the albums out (`POST /rilti/shelf`). Quiet — a
 *  read expressed as a POST because it carries a body, like chunk's search. */
export const shelf_of = (rows) =>
	fetchJson("/rilti/shelf", { body: rows, quiet: true }).then((v) => v.json());

/** Both halves in one call, which is what the Artists tab asks for — plus the
 *  rows themselves, which the Playlists tab resolves a playlist's stored ids
 *  against (`playlists.js`'s `resolved`). The drill folds nothing here: the box
 *  already grouped, and `browse.js` only orders what it is handed. */
export async function load_shelf() {
	const { rows, complete, said } = await rows_of();
	return { albums: await shelf_of(rows), rows, complete, said };
}
