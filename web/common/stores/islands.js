// The islands' loaders: one lazy `import()` per registry entry, plus the
// mount. Only the shell's entry (`apps/talebox/shell.js`) imports this file
// — the registry itself stays loader-free so the guest door can share it
// (see the note at the top of `@stores/registry`).
//
// Islands are true `() => import(...)`: a member who never opens vreji
// never downloads it. The shell is the *only* member door for these apps
// (config/routes.toml `app = true`), which is what makes the lazy split
// possible — an island root that is also another target's entry used to
// trip `@parcel/bundler-default`'s `assert(assets.length === 1)`.
//
// Each import points at the app's `island.js` seam, never its Index.svelte
// directly — see the seam's own comment for the (bundler) reason.
import { match_route } from "./registry";
import Home from "../../apps/talebox/Home.svelte";

const ISLANDS = {
	// Eager on purpose: home is the shell's fallback island — it renders on
	// first paint for most members, so laziness buys nothing.
	talebox: async () => ({ default: Home }),
	auth: () => import("../../apps/auth/island.js"),
	chunk: () => import("../../apps/chunk/island.js"),
	media: () => import("../../apps/media/island.js"),
	vreji: () => import("../../apps/vreji/island.js"),
};

/**
 * Mount the island for the current path into `host`, as its own Svelte root
 * (not a component in the shell's tree — Svelte 4 has no error boundaries, so
 * roots are the blast-radius isolation; docs/ui/plan.md, "The shape").
 *
 * Async, because islands are lazy. Returns `{ entry, destroy }`; the destroy
 * is the island's half of the destroy contract — it unmounts the root, and
 * the root releases whatever it borrowed (chunk's socket, its listeners).
 * The caller's half is calling it before mounting the next one.
 */
export async function mount_island(host, path = location.pathname) {
	const entry = match_route(path);
	const mod = await ISLANDS[entry.name]();
	// The hue tilt is set on <body> — the `.hue-scope` element — not on the
	// island host or :root. `.hue-scope` re-runs the palette block, and it
	// declares its own `--hue-offset: 0`, so the offset must be set *on* that
	// element (inline beats the rule) for the tilt to take; setting it on :root
	// would be overridden by `.hue-scope`'s own `0`. Registering
	// --hue-offset (water.css) makes this fade the palette, not snap it.
	document.body.style.setProperty("--hue-offset", entry.hue_offset ?? 0);
	const instance = new mod.default({ target: host, props: entry.props ?? {} });
	return { entry, destroy: () => instance.$destroy() };
}
