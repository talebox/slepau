// import fs from 'fs';
// export const emoji_db = fs.readFileSync(__dirname + '/emoji_index2.db');

import db_url from "url:./emoji_index2.db"
import { build_search } from "./parse.js"

/** The browser's half of the index: fetch the table, parse it (`parse.js`). */
export default async function init_search() {
	let db = await fetch(db_url, { cache: "force-cache" })
	return build_search(await db.arrayBuffer())
}
