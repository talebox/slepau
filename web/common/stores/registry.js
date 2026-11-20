// The view registry: the manifest the shell routes by, and the vocabulary
// every page may use to link into it — name, hue offset, route prefix per
// island. Deliberately *no* island roots here: the guest door's Gears and
// Home import this file for `app_href`, and an `import()` in a module two
// targets share is what used to trip `@parcel/bundler-default`'s
// `assert(assets.length === 1)`. The loaders live in `@stores/islands`,
// which only the shell's entry imports.
//
// samn and zarci are not islands: they are `optional` and not routed on the
// front door, so the shell's origin can't reach their apis — they keep
// their own standalone doors instead.
import { APP, IN_SHELL, island_prefix } from "@utils/base";
import { reaches } from "@utils/standing";

// `prefix` is never written out: `island_prefix` is the same function the app
// itself calls to build its `BASE` (`@utils/base`), so the shell and the island
// cannot disagree about where the island lives.
export const REGISTRY = [
	// talebox has no `teeth`: it is the *frame*, not a gear — the ring the app
	// gears mesh inside, and the serration in the parked chrome.
	{
		name: "talebox",
		hue_offset: 0,
		prefix: island_prefix("talebox"),
	},
	// The panel. It gates itself (`@comps/Gate.svelte`, admin) because in the
	// shell there is no door to ask at, and it is the last gear that used to
	// leave the shell — every federation ceremony now happens under the chrome.
	// `requires` mirrors that gate: what a member's claims must carry for the
	// home chrome to offer the gear at all (see `carried`).
	{
		name: "auth",
		hue_offset: 15,
		teeth: 20,
		prefix: island_prefix("auth"),
		requires: "admin",
	},
	// `search` names an island's search source for the chrome's overlay —
	// the group its hits stand under. A label and nothing else: the source
	// itself (`(query) => hits`) is loaded through the island's `island.js`
	// seam by `@stores/islands`, for the same reason the roots are — an
	// `import()` here would land in the guest door's bundle.
	//
	// `inline` names the kinds of resource an island renders *inside another*
	// — what `@comps/Resolve.svelte` asks when a record holds a `/x/{id}`
	// link. A kind is **no longer the id's shape alone** (`@utils/resolve`):
	// two quints are a chunk note's id *and* a tavla conversation's, four a
	// kurji media's *and* a tavla message node's, so this list is what
	// disambiguates — the entry an id's `app` names, or the candidates tried
	// in turn. The view itself is the seam's `Inline` export, loaded the same
	// lazy way; a kind no entry lists stays a plain link.
	{
		name: "chunk",
		hue_offset: -15,
		teeth: 24,
		prefix: island_prefix("chunk"),
		search: "Notes",
		inline: ["note"],
	},
	// The library keeps its lights down in both themes (`dark` → `.darkroom`,
	// water.css): the pictures are the only bright thing in that room.
	{
		name: "kurji",
		hue_offset: 30,
		teeth: 26,
		prefix: island_prefix("kurji"),
		dark: true,
		search: "Media",
		inline: ["media"],
	},
	// tavla gates itself (`@comps/Gate.svelte`, members). An island and not a
	// standalone door because — unlike samn/zarci — it *is* routed on the
	// front door, so the shell's origin reaches its api at /tavla/.
	//
	// `corner` is where this island's gear parks, and the one per-island fact
	// about the notch discipline: `@stores/islands` publishes it on <body> the
	// way `hue_offset` publishes the tilt, the stylesheet's three classes follow
	// it, and the machine reads it here. Tavla's drawer is the screen's left
	// edge and its head is a full-width bar, so the crescent, its name and the
	// launcher's hitbox take the *right* — the one corner this island can move
	// (docs/ui/chrome.md, "the notch discipline"). An entry that says nothing
	// gets the left.
	{
		name: "tavla",
		hue_offset: 45,
		teeth: 22,
		corner: "right",
		prefix: island_prefix("tavla"),
		// **The `history.state` key this island marks its own screen with**
		// (`apps/tavla/lib/screens.js::SCREEN`): the shell reads it to know an
		// outside landing already stands *on the surface* it was going to
		// (`apps/talebox/shell.js::land_outside`), so a warm notice for the chat
		// on screen is a no-op rather than a stack of the same URL twice. The
		// string is written here because the registry is loader-free (guest doors
		// import it); `screens.js` is the one place it means a screen.
		screen: "tavla_screen",
		// Tavla's source is its own box, asked over the socket the island
		// already holds: the caller's conversations, never anyone else's
		// (`slepau/tavla/src/conversation/view.rs::search`).
		search: "Chats",
		// A chat, rendered in place: tavla's conversation ids are a chunk
		// note's own two quints (`slepau/tavla/src/conversation.rs`), so a
		// row from tavla is the one thing that can say which of the two it is
		// — and a **message**, a four-quint node key, in the reply bar's own
		// shape (`Inline.svelte` picks the record the id's shape names).
		inline: ["conversation", "message"],
	},
	// vreji gates itself (`@comps/Gate.svelte`). It has no entry in `HOSTS`,
	// so no gear points at it — but a link that does reach it stays in the
	// shell like every other island.
	{
		name: "vreji",
		hue_offset: -30,
		teeth: 18,
		prefix: island_prefix("vreji"),
		requires: "super",
	},
	// The listening (`docs/rilti.md`, slices 1–2: the shelf and the play log).
	// Geared, so a member meets it on the machine like every other island; no
	// `search` and no `inline` yet — it is one screen with one tab, and a
	// source or a kind that answers nothing is a promise the next slice has to
	// keep.
	{
		name: "rilti",
		hue_offset: 75,
		teeth: 20,
		prefix: island_prefix("rilti"),
	},
];

/** The island a path with no home of its own falls back to. */
export const HOME = REGISTRY.find((e) => e.prefix === APP);

/**
 * An island's gear, in teeth — the one number the whole machine is solved
 * from, and now the registry's, because two places need the same answer and
 * they are not the same screen: the machine sizes every gear from it, and the
 * chrome draws *this* island's gear alone (docs/ui/chrome.md, "The anatomy").
 * They used to be a literal in `Home.svelte`, which is a hard place for the
 * chrome to read.
 */
export const BASE_TEETH = 26; // a size-1 gear
export const teeth_of = (name) =>
	REGISTRY.find((e) => e.name === name)?.teeth ?? BASE_TEETH;
/** …and the same table in the relative units `Gears` takes. */
export const SIZES = Object.fromEntries(
	REGISTRY.filter((e) => e.teeth).map((e) => [e.name, e.teeth / BASE_TEETH])
);

/**
 * The standalone doors' tilts — doors, not islands: no teeth, no loader;
 * they tilt at `:root` in their own scss and `scripts/optics.nu` mirrors
 * them. Kept beside the registry so the whole fan is one table and a new
 * offset can't silently collide (registry.test.js holds it unique).
 */
export const DOOR_HUES = { samn: 60, zarci: -45 };
/** Every app's hue tilt, islands and doors in one map — the fan. */
export const HUES = {
	...Object.fromEntries(REGISTRY.map((e) => [e.name, e.hue_offset ?? 0])),
	...DOOR_HUES,
};

/**
 * A link into another island, in whichever shape this box is served in.
 *
 * `hosts.js` already decided the door shape: a subdomain per app when we're
 * on a real `talebox.` host, a path prefix when we're not. Crossing to an app
 * that isn't an island is a page load; the *call site* shouldn't have to
 * know which — so every cross-app link goes through here.
 *
 * And once an app *is* an island, a link to it from inside the shell must
 * stay inside the shell: bouncing a member out to chunk's old door to read
 * their conflicts would throw away the chrome and reload the world to reach
 * a component already sitting in this bundle. `/app/…` is the app's own
 * route space and rebases onto the island's prefix; anything else (an
 * export, a raw endpoint) is a real link to the real door, untouched.
 */
export function app_href(name, path = "") {
	if (IN_SHELL && path.startsWith(APP)) {
		const entry = REGISTRY.find((e) => e.name === name);
		if (entry) return entry.prefix + path.slice(APP.length);
	}
	const base = globalThis.HOSTS?.[name]?.href;
	if (!base) return `/${name}${path}`;
	return base.replace(/\/$/, "") + path;
}

/** An island's name, as a person reads it. */
export const label_of = (name) => name[0].toUpperCase() + name.slice(1);

/** An app's door with no trailing slash, in whichever shape we're served. */
export const door_of = (name) =>
	(globalThis.HOSTS?.[name]?.href ?? `/${name}/`).replace(/\/$/, "");

/** May these claims open this entry's island? An entry with no `requires`
 * is everyone's. No claims — logged out, a guest, or the whoami still in
 * flight — opens everything: they land on login anyway, and the door is the
 * place to ask, never the launcher. */
const permits = (e, claims) =>
	!e.requires ||
	!claims?.user ||
	claims.user === "public" ||
	reaches(claims, e.requires);

/**
 * The islands this box actually carries — one gear each, in registry order.
 *
 * A function and not a constant: `HOSTS` is filled in by `hosts.js` at load,
 * and a module-level answer would be computed before it exists.
 *
 * `claims` (optional, `@stores/user`'s) trims the list to what this member
 * may actually open — a gear that only leads to the "insufficient access"
 * screen is not a door, it's a wall painted like one. Callers re-ask once
 * `user_promise` settles; with no claims every gear shows (see `permits`).
 *
 * `teeth` is the giveaway for what belongs here: talebox has none because it
 * is the *frame*, not a gear. The machine used to keep its own list of names
 * and its own table of hues beside this one, which is two files describing
 * one set of islands — and the way a new island gets a gear everywhere except
 * the one screen that is only gears.
 */
export const carried = (claims) =>
	REGISTRY.filter(
		(e) => e.teeth && globalThis.HOSTS?.[e.name] && permits(e, claims),
	).map((e) => ({
		name: e.name,
		label: label_of(e.name),
		hue: e.hue_offset ?? 0,
		// Straight to the app, never the app's front door: a gear is a member's
		// way into the thing, and `/` is the guest pitch they'd only be bounced
		// off. Through `app_href`, so that inside the shell a gear for an app
		// that has *become* an island stays in the shell — otherwise the most
		// obvious way to reach chunk is the one way that guarantees a
		// cross-origin page load (new document, new bundle, new socket) and the
		// island machinery never gets asked.
		href: app_href(e.name, "/app"),
		// The probe is always the real door: it asks whether *that* service is
		// answering, not whether this page can render it.
		health: door_of(e.name) + "/health",
	}));

/** Does `path` sit inside this entry's route space? */
export const owns = (entry, path) =>
	path === entry.prefix || path.startsWith(entry.prefix + "/");

// Match a path against the registry. Longest prefix wins, so /app/chunk isn't
// swallowed by /app; the home island is the default — an unmapped path under
// /app lands there rather than blanking the shell.
export function match_route(path) {
	let best;
	for (const entry of REGISTRY) {
		if (owns(entry, path)) {
			if (!best || entry.prefix.length > best.prefix.length) best = entry;
		}
	}
	return best ?? HOME;
}
