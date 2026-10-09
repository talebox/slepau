/**
 * Where an app's routes live. The whole rule, once.
 *
 * Four things used to decide this, and each was re-derived at every call site:
 * the door shape (`<app>.talebox.dev/app` vs `localhost/<app>/app`), the
 * guest/member split (`/` vs `/app`), whether we're behind the app's own door
 * or inside the Talebox shell, and — because the front door already reserves
 * `/<app>/*` for the service proxy — the fact that the two shapes put the
 * segments in *opposite* order:
 *
 *     own door, subdomain     chunk.talebox.dev / app  /well/x
 *     own door, path shape    localhost /chunk / app   /well/x
 *     the shell               talebox.dev / app/chunk  /well/x
 *                             └──────── BASE ───────┘ └ app-relative ┘
 *
 * All four are the same question — *what absolute string does this app's route
 * space start with?* — so they get one answer, `BASE`, and everything inside an
 * app is written relative to it. No component mentions `PREFIX` or `SHELL`;
 * `web/common/utils/base.test.js` keeps it that way.
 *
 * Imports nothing, on purpose: the guest doors pull this in, and they must not
 * drag a router or a store (and a websocket) along for the ride.
 */

/** The one segment every app's member-side routes hang from. */
export const APP = "/app";

/**
 * Are we an island inside the Talebox shell, rather than behind the app's own
 * door? Only for deciding what an app *draws* — the chrome carries the honesty
 * slot and the identity for every island, so an app's own copies stand down.
 * Never for building a route: that's `BASE`.
 */
export const IN_SHELL = !!globalThis.SHELL;

/**
 * An island's prefix inside the shell. `talebox`'s own island is the shell
 * root itself — it isn't reached through a deeper segment.
 */
export const island_prefix = (name) =>
	name === "talebox" ? APP : `${APP}/${name}`;

/**
 * The absolute prefix of `name`'s route space, in whichever door this page was
 * served through. `globalThis.PREFIX` (the served path prefix) and
 * `globalThis.SHELL` are set by a classic script in each html, because a
 * deferred module can't answer this before a router needs it.
 */
export const app_base = (name) =>
	globalThis.SHELL ? island_prefix(name) : `${globalThis.PREFIX ?? ""}${APP}`;

/**
 * The guest side of a door: routes that hang off the served prefix alone,
 * before `/app` — chunk's `/preview/:id`. A guest page is only ever served
 * behind an app's own door (the shell has no guest side; an island is always
 * the member side), so there is no shell shape to swap and no `/app` to add.
 * A router wants a non-empty basepath, so the subdomain shape's empty prefix
 * is the root.
 */
export const door_base = () => globalThis.PREFIX || "/";

/**
 * What an app imports: its base, and `at()` to build a link from an
 * app-relative path.
 *
 *     // web/apps/auth/base.js
 *     export const { BASE, at } = app_routes("auth")
 *
 *     <Link to={at("/fed")}>          navigate(at(`/sites/${id}/users`))
 *
 * A call site never sees a door shape again, which is what makes adopting an
 * app as an island a two-line change instead of a hunt through its strings.
 */
export function app_routes(name) {
	const BASE = app_base(name);
	return { BASE, at: (path = "") => `${BASE}${path}` };
}
